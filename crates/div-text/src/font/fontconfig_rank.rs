//! What Fontconfig ranks first among the installed sfnt fonts.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::marker::PhantomData;
use std::ptr;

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

// Fontconfig's documented C interface. Skia links the same library.
const MATCH_PATTERN: c_int = 0;
const RESULT_MATCH: c_int = 0;
const SYSTEM_FONTS: c_int = 0;
const APPLICATION_FONTS: c_int = 1;

#[link(name = "fontconfig")]
extern "C" {
    fn FcInitBringUptoDate() -> c_int;
    fn FcConfigReference(config: *mut Config) -> *mut Config;
    fn FcConfigDestroy(config: *mut Config);
    fn FcConfigGetFonts(config: *mut Config, set: c_int) -> *mut FontSet;
    fn FcConfigSubstitute(config: *mut Config, pattern: *mut Pattern, kind: c_int) -> c_int;
    fn FcDefaultSubstitute(pattern: *mut Pattern);
    fn FcFontSetCreate() -> *mut FontSet;
    fn FcFontSetDestroy(set: *mut FontSet);
    fn FcFontSetAdd(set: *mut FontSet, font: *mut Pattern) -> c_int;
    fn FcFontSetMatch(
        config: *mut Config,
        sets: *mut *mut FontSet,
        count: c_int,
        pattern: *mut Pattern,
        result: *mut c_int,
    ) -> *mut Pattern;
    fn FcPatternCreate() -> *mut Pattern;
    fn FcPatternReference(pattern: *mut Pattern);
    fn FcPatternDestroy(pattern: *mut Pattern);
    fn FcPatternAddString(
        pattern: *mut Pattern,
        object: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn FcPatternAddInteger(pattern: *mut Pattern, object: *const c_char, value: c_int) -> c_int;
    fn FcPatternGetString(
        pattern: *const Pattern,
        object: *const c_char,
        index: c_int,
        value: *mut *const c_char,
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

/// One installed font, for as long as its owner lives.
pub(super) struct InstalledFont<'a> {
    /// A live pattern. Only this module makes these values.
    pattern: *mut Pattern,
    owner: PhantomData<&'a ()>,
}

impl<'a> InstalledFont<'a> {
    /// All names of its family: other languages, and older naming schemes.
    pub(super) fn names(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        let pattern = self.pattern;
        (0..)
            .map_while(move |index| {
                // SAFETY: the pattern lives for 'a, and its strings with it.
                unsafe { string(pattern, c"family", index) }
            })
            .filter_map(|name| name.to_str().ok())
    }

    pub(super) fn has_character(&self, character: char) -> bool {
        let mut set = ptr::null();
        // SAFETY: the pattern is live, and it owns the set it returns.
        unsafe {
            FcPatternGetCharSet(self.pattern, c"charset".as_ptr(), 0, &raw mut set) == RESULT_MATCH
                && !set.is_null()
                && FcCharSetHasChar(set, character.into()) != 0
        }
    }

    /// The formats Chrome draws text with. Bitmap and Type 1 fonts have others.
    fn is_sfnt(&self) -> bool {
        // SAFETY: the pattern is live.
        let format = unsafe { string(self.pattern, c"fontformat", 0) };
        format.is_some_and(|format| format == c"TrueType" || format == c"CFF")
    }
}

/// # Safety
/// `pattern` is live for `'a`.
unsafe fn string<'a>(pattern: *const Pattern, object: &CStr, index: c_int) -> Option<&'a CStr> {
    let mut value = ptr::null();
    let result = FcPatternGetString(pattern, object.as_ptr(), index, &raw mut value);
    (result == RESULT_MATCH && !value.is_null()).then(|| CStr::from_ptr(value))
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

/// The names of the family that Fontconfig ranks first for this request,
/// among the installed sfnt fonts that `keep` accepts. The first one is the
/// name the font manager uses. Empty if there is no such font.
pub(super) fn first_family(
    family: &str,
    style: Option<FontStyle>,
    locales: &[&str],
    keep: impl Fn(&InstalledFont) -> bool,
) -> Vec<String> {
    ranked_first(family, style, locales, keep).unwrap_or_default()
}

fn ranked_first(
    family: &str,
    style: Option<FontStyle>,
    locales: &[&str],
    keep: impl Fn(&InstalledFont) -> bool,
) -> Option<Vec<String>> {
    let family = CString::new(family).ok()?;
    let locales: Vec<CString> = locales
        .iter()
        .filter_map(|locale| CString::new(*locale).ok())
        .collect();
    // SAFETY: every pointer passed on is checked for null and lives in an
    // `Owned` or in a set of the configuration, which outlives its use here.
    // The strings end in NUL, and Fontconfig copies those it keeps. It counts
    // the references of a pattern, so each one in `candidates` is its own.
    unsafe {
        // Fonts installed since the last look; this has a time limit of its own.
        FcInitBringUptoDate();
        let config = Owned::new(FcConfigReference(ptr::null_mut()), FcConfigDestroy)?;
        let candidates = Owned::new(FcFontSetCreate(), FcFontSetDestroy)?;
        for set in [SYSTEM_FONTS, APPLICATION_FONTS] {
            for font in fonts(FcConfigGetFonts(config.0, set)) {
                if font.is_sfnt() && keep(&font) {
                    FcPatternReference(font.pattern);
                    if FcFontSetAdd(candidates.0, font.pattern) == 0 {
                        FcPatternDestroy(font.pattern);
                    }
                }
            }
        }

        let request = Owned::new(FcPatternCreate(), FcPatternDestroy)?;
        if !family.is_empty() {
            FcPatternAddString(request.0, c"family".as_ptr(), family.as_ptr());
        }
        for locale in &locales {
            FcPatternAddString(request.0, c"lang".as_ptr(), locale.as_ptr());
        }
        if let Some(style) = style.map(Style::new) {
            FcPatternAddInteger(request.0, c"slant".as_ptr(), style.slant);
            FcPatternAddInteger(request.0, c"weight".as_ptr(), style.weight);
            FcPatternAddInteger(request.0, c"width".as_ptr(), style.width);
        }
        FcConfigSubstitute(config.0, request.0, MATCH_PATTERN);
        FcDefaultSubstitute(request.0);

        let mut sets = [candidates.0];
        let mut result = -1;
        let first = Owned::new(
            FcFontSetMatch(config.0, sets.as_mut_ptr(), 1, request.0, &raw mut result),
            FcPatternDestroy,
        )?;
        let first = InstalledFont {
            pattern: first.0,
            owner: PhantomData,
        };
        let mut names: Vec<String> = first.names().map(str::to_owned).collect();
        // A face may lack the name that comes first in others of its family.
        let own = names.len();
        for font in fonts(candidates.0) {
            if font
                .names()
                .any(|name| names[..own].iter().any(|own| own == name))
            {
                for name in font.names() {
                    if !names.iter().any(|known| known == name) {
                        names.push(name.to_owned());
                    }
                }
            }
        }
        Some(names)
    }
}

/// # Safety
/// `set` is null or a set that lives for `'a` and does not change.
unsafe fn fonts<'a>(set: *const FontSet) -> impl Iterator<Item = InstalledFont<'a>> {
    let count = if set.is_null() || (*set).fonts.is_null() {
        0
    } else {
        usize::try_from((*set).count).unwrap_or(0)
    };
    (0..count).map(move |index| InstalledFont {
        pattern: *(*set).fonts.add(index),
        owner: PhantomData,
    })
}

//! The `text-transform` property: case, width, kana and math transforms of a run of text.
//!
//! The transforms follow CSS Text Module Level 3, §2.1 (`capitalize`, `uppercase`, `lowercase`, `full-width`,
//! `full-size-kana`) and Level 4, §2.1 (`math-auto`, defined by MathML Core, §4.2). Where the specifications leave a
//! choice to the user agent, the behaviour is the one measured in Chrome 147: the oracle
//! `tests/fidelity/fixtures/text-transform-v1/chromium-linux.json` (made by
//! `tools/qualification/capture_text_transform_oracle.py`), and six follow-up captures made by the same script
//! (`--set capture-1` to `--set capture-6`), `text-transform-v1/chromium-linux-capture-1.json` to `-6.json`. "Capture
//! N" below means the file `chromium-linux-capture-N.json`; the tests read all seven files.
//!
//! All character data is Unicode 16.0, the version Chrome 147's case mapping follows: letters that Unicode 17.0 added
//! have no case mapping here, as in Chrome (fixture case `unicode17`). The standard library's case conversions follow
//! a later Unicode version and are therefore not used; the tables at the end of this file are generated from the
//! Unicode 16.0 data files by `tools/unicode/gen_transform_tables.py`.
//!
//! Rules inferred from the measurements, beyond what the specifications state:
//!
//! - `capitalize` is not language-sensitive and uses the simple titlecase mapping (`UnicodeData.txt` field 14), so
//!   ligatures, `ß` and other letters whose titlecase is more than one character keep their form (fixture cases
//!   `ligatures`, `titlecase_first`, `one_to_many` under every language; `turkish` and `dutch` under `tr` and `nl`).
//! - `capitalize` titlecases the first character of every word, whatever its general category, and also uppercase
//!   letters (fixture cases `digits`, `circled`, `digraphs`); it never changes a character outside the Basic
//!   Multilingual Plane (captures 3 and 4).
//! - Words are the word-boundary segments of UAX #29, split further after a full stop, a colon and their small and
//!   fullwidth forms U+FE55, U+FF0E and U+FF1A, after a character Unicode 16.0 does not assign, and after the
//!   ideographic iteration marks (fixture case `punctuation`; capture 1, part B; capture 6, part A). After such a split,
//!   only the characters UAX #29 rule WB4 ignores are passed over before the titlecased letter (capture 6, part A).
//! - `uppercase` maps Georgian Mkhedruli and Mtavruli letters to Mkhedruli (fixture case `scripts`; capture 3, part B).
//! - Greek (`el`) `uppercase` drops accents and breathings, keeps the dialytika, writes the ypogegrammeni as a capital
//!   iota, adds a dialytika to an iota or upsilon after an accented vowel, and keeps the accent of an eta that stands
//!   alone as a word (`greek_uppercase`; fixture cases `greek*` under `el`, captures 1 to 3 and 6).
//! - Dutch (`nl`) has no rule of its own: Chrome writes `ij` at the start of a word as `Ij` under `capitalize`
//!   (fixture cases `dutch`, `dutch_ij` under `nl`).

use std::cmp::Ordering;

use div_style::TextTransform;
use unicode_segmentation::UnicodeSegmentation;

/// Applies the computed `text-transform` value `transform` to `text`, whose content language is `locale` (a BCP 47
/// language tag such as `tr` or `el-GR`, or `None` when the language is not known).
///
/// The language selects the language-sensitive case mappings of `SpecialCasing.txt` (Turkish and Azeri, Lithuanian)
/// and Chrome's Greek uppercasing (CSS Text 3, §2.1.1). The output may have more or fewer characters than the input:
/// `uppercase` writes `ß` as `SS`, and the conditional mappings add and remove combining marks. `capitalize`,
/// `full-width`, `full-size-kana` and `math-auto` keep the number of characters.
pub fn apply_text_transform(text: &str, transform: TextTransform, locale: Option<&str>) -> String {
    match transform {
        TextTransform::None => text.to_owned(),
        TextTransform::Uppercase => {
            let chars: Vec<char> = text.chars().collect();
            match Language::of(locale) {
                Language::Greek => greek_uppercase(&chars),
                language => uppercase(&chars, language),
            }
        }
        TextTransform::Lowercase => {
            let chars: Vec<char> = text.chars().collect();
            lowercase(&chars, Language::of(locale))
        }
        TextTransform::Capitalize => capitalize(text),
        TextTransform::FullWidth => text.chars().map(full_width_form).collect(),
        TextTransform::FullSizeKana => text.chars().map(full_size_kana).collect(),
        TextTransform::MathAuto => math_auto(text),
    }
}

/// The languages whose case mappings differ from Unicode's default ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    /// No language-specific rule.
    Default,
    /// Turkish (`tr`) and Azeri (`az`): the dotted and dotless i (`SpecialCasing.txt`).
    Turkic,
    /// Lithuanian (`lt`): the dot above the i (`SpecialCasing.txt`).
    Lithuanian,
    /// Greek (`el`): Chrome's uppercasing without accents ([`greek_uppercase`]).
    Greek,
}

impl Language {
    /// The language of a BCP 47 tag, from its primary language subtag compared without case. Chrome applies the
    /// rules for `tr-TR`, `TR`, `tr_TR`, `az-Latn` and `az-Cyrl`, but not for the three-letter `tur` (capture 1,
    /// part C), and the Greek rule for `el-GR`, `EL` and `el-Latn` but not for `grc` (capture 1, part A).
    fn of(locale: Option<&str>) -> Self {
        let primary = locale
            .and_then(|tag| tag.split(|c| c == '-' || c == '_').next())
            .unwrap_or("");
        if primary.eq_ignore_ascii_case("tr") || primary.eq_ignore_ascii_case("az") {
            Language::Turkic
        } else if primary.eq_ignore_ascii_case("lt") {
            Language::Lithuanian
        } else if primary.eq_ignore_ascii_case("el") {
            Language::Greek
        } else {
            Language::Default
        }
    }
}

/// U+0307 COMBINING DOT ABOVE, the subject of the Turkic and Lithuanian conditions.
const COMBINING_DOT_ABOVE: char = '\u{307}';

/// `uppercase` (CSS Text 3, §2.1): the full uppercase mappings of `UnicodeData.txt` and `SpecialCasing.txt`, with the
/// Turkic and Lithuanian conditional mappings of `SpecialCasing.txt` when the language asks for them.
///
/// - Turkic: `i` becomes `İ` (U+0130).
/// - Lithuanian: a dot above after a soft-dotted letter is removed (condition `After_Soft_Dotted`: a `Soft_Dotted`
///   character before it with no character of combining class 0 or 230 between).
fn uppercase(chars: &[char], language: Language) -> String {
    let mut out = String::with_capacity(chars.len());
    let mut after_soft_dotted = false;
    for &c in chars {
        let removed =
            language == Language::Lithuanian && c == COMBINING_DOT_ABOVE && after_soft_dotted;
        if !removed {
            if language == Language::Turkic && c == 'i' {
                out.push('\u{130}');
            } else {
                push_uppercase(&mut out, c);
            }
        }
        if combining_class(c) != CombiningClass::Other {
            after_soft_dotted = in_ranges(SOFT_DOTTED, c);
        }
    }
    out
}

/// `lowercase` (CSS Text 3, §2.1): the full lowercase mappings, the `Final_Sigma` condition of Unicode's Default Case
/// Conversion (The Unicode Standard, §3.13), and the Turkic and Lithuanian conditional mappings of
/// `SpecialCasing.txt`:
///
/// - Turkic: `İ` becomes `i`; `I` becomes `ı` unless a dot above follows (`Before_Dot`), and that dot above is then
///   removed (`After_I`).
/// - Lithuanian: `I`, `J` and `Į` keep a dot above when another accent above follows (`More_Above`), and `Ì`, `Í`
///   and `Ĩ` become `i` with a dot above and their accent.
///
/// The Turkic and Lithuanian conditions look across characters whose combining class is neither 0 nor 230 only, so
/// their scans ahead stop at the next base character. `Final_Sigma` ([`followed_by_cased`]) looks across
/// case-ignorable characters instead, and those may have class 0 (`'`, `.`, U+00AD); its scan stops at the next
/// character that is not case-ignorable. Every scan therefore ends at a character the pass reaches next, and the whole
/// pass stays linear.
fn lowercase(chars: &[char], language: Language) -> String {
    let mut out = String::with_capacity(chars.len());
    let mut after_capital_i = false;
    let mut after_cased = false;
    for (index, &c) in chars.iter().enumerate() {
        let rest = &chars[index + 1..];
        match (language, c) {
            (Language::Turkic, '\u{130}') => out.push('i'),
            (Language::Turkic, COMBINING_DOT_ABOVE) if after_capital_i => {}
            (Language::Turkic, 'I') => out.push(if followed_by_dot_above(rest) {
                'i'
            } else {
                '\u{131}'
            }),
            (Language::Lithuanian, 'I' | 'J' | '\u{12E}') if more_above(rest) => {
                out.push(simple_lowercase(c));
                out.push(COMBINING_DOT_ABOVE);
            }
            (Language::Lithuanian, '\u{CC}') => out.push_str("i\u{307}\u{300}"),
            (Language::Lithuanian, '\u{CD}') => out.push_str("i\u{307}\u{301}"),
            (Language::Lithuanian, '\u{128}') => out.push_str("i\u{307}\u{303}"),
            (_, '\u{3A3}') => out.push(if after_cased && !followed_by_cased(rest) {
                '\u{3C2}'
            } else {
                '\u{3C3}'
            }),
            // The one unconditional lowercase mapping of `SpecialCasing.txt` that differs from the simple one.
            (_, '\u{130}') => out.push_str("i\u{307}"),
            _ => out.push(simple_lowercase(c)),
        }
        if combining_class(c) != CombiningClass::Other {
            after_capital_i = c == 'I';
        }
        if in_ranges(CASED, c) {
            after_cased = true;
        } else if !in_ranges(CASE_IGNORABLE, c) {
            after_cased = false;
        }
    }
    out
}

/// `Before_Dot` (`SpecialCasing.txt`): a dot above follows, with only characters of combining class other than 0 and
/// 230 between.
fn followed_by_dot_above(rest: &[char]) -> bool {
    next_class_zero_or_above(rest) == Some(COMBINING_DOT_ABOVE)
}

/// `More_Above` (`SpecialCasing.txt`): a character of combining class 230 follows, with only characters of combining
/// class other than 0 and 230 between.
fn more_above(rest: &[char]) -> bool {
    next_class_zero_or_above(rest).is_some_and(|c| combining_class(c) == CombiningClass::Above)
}

/// The first character of `rest` whose combining class is 0 or 230.
fn next_class_zero_or_above(rest: &[char]) -> Option<char> {
    rest.iter()
        .copied()
        .find(|&c| combining_class(c) != CombiningClass::Other)
}

/// The second half of `Final_Sigma` (The Unicode Standard, §3.13, table 3-17) negated: a cased letter follows, with
/// only case-ignorable characters between.
fn followed_by_cased(rest: &[char]) -> bool {
    rest.iter()
        .copied()
        .find(|&c| in_ranges(CASED, c) || !in_ranges(CASE_IGNORABLE, c))
        .is_some_and(|c| in_ranges(CASED, c))
}

/// Where an accent of the previous Greek vowel came from, for the dialytika rule of [`greek_uppercase`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GreekAccent {
    /// The previous character is not an accented Greek vowel.
    None,
    /// The vowel is a precomposed character with an accent (`ά`).
    Precomposed,
    /// The vowel's accent is a combining mark that follows it (`α` U+0301).
    Combining,
}

/// Flag of [`GREEK_LETTERS`]: the decomposition has an accent (varia, oxia or tonos, perispomeni).
const GREEK_ACCENT: u8 = 1;
/// Flag of [`GREEK_LETTERS`]: the decomposition has a dialytika.
const GREEK_DIALYTIKA: u8 = 2;
/// Flag of [`GREEK_LETTERS`]: the decomposition has a ypogegrammeni.
const GREEK_YPOGEGRAMMENI: u8 = 4;

/// Greek (`el`) `uppercase`, which CSS Text 3, §2.1.1 leaves to "appropriate language-specific rules" beyond
/// `SpecialCasing.txt`. Each Greek letter is taken with the Greek diacritics that follow it directly (U+0300, U+0301,
/// U+0304, U+0306, U+0308, U+0313, U+0314, U+0340 to U+0345); every other character is uppercased as in
/// [`push_uppercase`]. Rules measured in Chrome 147:
///
/// 1. Accents (varia, oxia, tonos, perispomeni), breathings, the koronis, the vrachy and the macron are dropped, from
///    precomposed letters and from combining marks (fixture `greek_accents`; capture 1, part A).
/// 2. The dialytika is kept: precomposed (`ΐ`, `ῒ`, `ϊ`) as `Ϊ`/`Ϋ`, combining as U+0308 after the capital (capture
///    1, part A). A letter with a dialytika and no precomposed capital form gets U+0308 after the capital: `ϔ`
///    (U+03D4) becomes `ϒ` U+0308, and `ϓ` (U+03D3) becomes `ϒ` (capture 6, part B).
/// 3. The ypogegrammeni becomes a capital iota after the letter (fixture `greek_iota`).
/// 4. An iota or upsilon after a vowel with an accent (not a breathing alone) gets a dialytika, as the accent showed
///    that the two vowels are not a diphthong: composed into `Ϊ`/`Ϋ` after a precomposed accented vowel, U+0308
///    after a vowel whose accent was a combining mark (fixture `greek_accents`; captures 1 and 2, part C).
/// 5. An eta with an accent and no ypogegrammeni that stands alone as a word (no cased letter before or after it,
///    across case-ignorable characters) keeps its accent: a precomposed one as `Ή` (U+0389), combining ones as one
///    U+0301 (captures 2 and 3).
///
/// Non-Greek combining marks end a letter's diacritics, and a Greek diacritic after them is kept (capture 2, part C).
/// U+1FBE GREEK PROSGEGRAMMENI, which decomposes canonically to `ι`, counts as an iota for every rule (capture 6,
/// part B).
fn greek_uppercase(chars: &[char]) -> String {
    let mut out = String::with_capacity(chars.len() * 2);
    let mut previous = GreekAccent::None;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        let Some((base, flags)) = greek_letter(c) else {
            push_uppercase(&mut out, c);
            previous = GreekAccent::None;
            index += 1;
            continue;
        };
        let mut end = index + 1;
        let mut combining_accent = false;
        let mut combining_dialytika = false;
        let mut ypogegrammeni = flags & GREEK_YPOGEGRAMMENI != 0;
        while let Some(&mark) = chars.get(end) {
            match mark {
                '\u{300}' | '\u{301}' | '\u{340}' | '\u{341}' | '\u{342}' => {
                    combining_accent = true
                }
                '\u{344}' => {
                    combining_accent = true;
                    combining_dialytika = true;
                }
                '\u{308}' => combining_dialytika = true,
                '\u{345}' => ypogegrammeni = true,
                '\u{304}' | '\u{306}' | '\u{313}' | '\u{314}' | '\u{343}' => {}
                _ => break,
            }
            end += 1;
        }
        let precomposed_accent = flags & GREEK_ACCENT != 0;
        let dialytika = flags & GREEK_DIALYTIKA != 0 || combining_dialytika;
        let capital = simple_uppercase(base);
        if matches!(base, '\u{3B7}' | '\u{397}')
            && (precomposed_accent || combining_accent)
            && !ypogegrammeni
            && stands_alone(chars, index, end)
        {
            if precomposed_accent {
                out.push('\u{389}');
            } else {
                out.push('\u{397}');
                out.push('\u{301}');
            }
            if dialytika {
                out.push('\u{308}');
            }
            previous = GreekAccent::None;
            index = end;
            continue;
        }
        let iota_or_upsilon = matches!(base, '\u{3B9}' | '\u{3C5}' | '\u{399}' | '\u{3A5}');
        if flags & GREEK_DIALYTIKA != 0 || (iota_or_upsilon && previous == GreekAccent::Precomposed)
        {
            match capital {
                '\u{399}' => out.push('\u{3AA}'),
                '\u{3A5}' => out.push('\u{3AB}'),
                _ => {
                    out.push(capital);
                    out.push('\u{308}');
                }
            }
        } else if combining_dialytika || (iota_or_upsilon && previous == GreekAccent::Combining) {
            out.push(capital);
            out.push('\u{308}');
        } else {
            out.push(capital);
        }
        if ypogegrammeni {
            out.push('\u{399}');
        }
        previous = if !is_greek_vowel(base) {
            GreekAccent::None
        } else if precomposed_accent {
            GreekAccent::Precomposed
        } else if combining_accent {
            GreekAccent::Combining
        } else {
            GreekAccent::None
        };
        index = end;
    }
    out
}

/// A Greek letter as its base letter and [`GREEK_LETTERS`] flags: precomposed letters from their canonical
/// decomposition, other cased characters of the Greek and Coptic and Greek Extended blocks as themselves.
fn greek_letter(c: char) -> Option<(char, u8)> {
    let code = u32::from(c);
    if let Ok(index) = GREEK_LETTERS.binary_search_by_key(&code, |&(letter, _, _)| letter) {
        let (_, base, flags) = GREEK_LETTERS[index];
        return char::from_u32(base).map(|base| (base, flags));
    }
    let greek_block = (0x370..=0x3FF).contains(&code) || (0x1F00..=0x1FFF).contains(&code);
    (greek_block && in_ranges(CASED, c)).then_some((c, 0))
}

/// The seven Greek vowels, small and capital.
fn is_greek_vowel(c: char) -> bool {
    "\u{3B1}\u{3B5}\u{3B7}\u{3B9}\u{3BF}\u{3C5}\u{3C9}\u{391}\u{395}\u{397}\u{399}\u{39F}\u{3A5}\u{3A9}".contains(c)
}

/// Whether the letter at `chars[start]`, with its marks up to `end`, has no cased letter before or after it once
/// case-ignorable characters are passed over. Uncased letters (Hebrew, Han) and digits do not count (capture 2,
/// part A; capture 3, part C). Each scan stops at the first character that is not case-ignorable.
fn stands_alone(chars: &[char], start: usize, end: usize) -> bool {
    let not_ignorable = |c: &&char| !in_ranges(CASE_IGNORABLE, **c);
    let before = chars[..start].iter().rev().find(not_ignorable);
    let after = chars[end..].iter().find(not_ignorable);
    !before.is_some_and(|&c| in_ranges(CASED, c)) && !after.is_some_and(|&c| in_ranges(CASED, c))
}

/// `capitalize` (CSS Text 3, §2.1): the first character of each word in titlecase.
///
/// Words are UAX #29 word-boundary segments (CSS Text 3, §2.1.1 suggests UAX #29), each split again after a full stop
/// or colon ([`ends_word`]). After such a split, the characters UAX #29 rule WB4 ignores ([`WORD_BREAK_IGNORED`]:
/// combining marks, format characters such as U+00AD) are passed over, and the next character starts the word
/// (capture 1, part B; capture 6, part A). A modifier letter such as `ʼ` (U+02BC), `ʰ` or `ˆ` is a letter to UAX #29
/// (ALetter), so it starts the word itself and the letter after it stays as it is (`a.ʼb` becomes `A.ʼb`, capture 6,
/// part A), as at the start of a text (`ʼab` stays, capture 1, part B). See [`capitalized`] for the mapping.
fn capitalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_word_bounds() {
        let mut chars = word.chars();
        let Some(first) = chars.next() else {
            continue;
        };
        out.push(capitalized(first));
        let mut pending = ends_word(first);
        for c in chars {
            if pending && !in_ranges(WORD_BREAK_IGNORED, c) {
                out.push(capitalized(c));
                pending = ends_word(c);
            } else {
                out.push(c);
                pending = pending || ends_word(c);
            }
        }
    }
    out
}

/// Whether a word ends after `c` although UAX #29 keeps it in the word.
///
/// - Chrome splits words at U+002E FULL STOP, U+003A COLON, U+FE55 SMALL COLON, U+FF0E FULLWIDTH FULL STOP and U+FF1A
///   FULLWIDTH COLON between letters (fixture case `punctuation`; capture 1, part B), and keeps them together across
///   the other MidLetter and MidNumLet characters: apostrophes, U+00B7, U+0387, U+05F4, U+2018, U+2024, U+2027,
///   U+FE13, U+FE52, U+FF07 (fixture case `apostrophes`; capture 1, part B).
/// - A character that Unicode 16.0 does not assign (such as the Unicode 17.0 letter U+A7CE) is no letter to Chrome
///   and ends the word (capture 1, part B), whatever Unicode version the segmenter follows.
/// - The iteration marks of the Han script, U+3005 IDEOGRAPHIC ITERATION MARK, U+303B VERTICAL IDEOGRAPHIC ITERATION
///   MARK and U+16FE3 OLD CHINESE ITERATION MARK, are words of their own, like the ideographs UAX #29 keeps out of
///   ALetter: `a.々b` becomes `A.々B` (capture 6, part A). The three are Alphabetic and not Ideographic, so default
///   UAX #29 data calls them ALetter and would join them to the letters around them.
fn ends_word(c: char) -> bool {
    matches!(
        c,
        '.' | ':' | '\u{FE55}' | '\u{FF0E}' | '\u{FF1A}' | '\u{3005}' | '\u{303B}' | '\u{16FE3}'
    ) || !assigned_in_unicode_16(c)
}

/// The titlecase that `capitalize` gives a word's first character: the simple titlecase mapping of `UnicodeData.txt`
/// (one character for one), applied to lowercase and uppercase letters alike (`Ǆ` becomes `ǅ`, fixture case
/// `digraphs`). Characters outside the Basic Multilingual Plane keep their form (captures 3 and 4: Adlam, Garay, Old
/// Hungarian, Deseret, Osage, Warang Citi, Medefaidrin, Vithkuqi).
fn capitalized(c: char) -> char {
    if u32::from(c) > 0xFFFF {
        return c;
    }
    match find(TITLECASE_EXCEPTIONS, u32::from(c), |&(first, last, _)| {
        (first, last)
    }) {
        Some(&(_, _, title)) => title.unwrap_or(c),
        None => simple_uppercase(c),
    }
}

/// `full-width` (CSS Text 3, §2.1.1): a character with a `<wide>` decomposition replaces the character it decomposes
/// to, and a character with a `<narrow>` decomposition becomes that decomposition (`UnicodeData.txt` field 5).
/// Chrome 147 does not support the value (the fixture's `keywords` record), so this follows the specification alone.
fn full_width_form(c: char) -> char {
    let code = u32::from(c);
    find(FULL_WIDTH_RUNS, code, |&(first, last, _)| (first, last))
        .and_then(|&(first, _, target)| char::from_u32(target + (code - first)))
        .unwrap_or(c)
}

/// `full-size-kana` (CSS Text 3, §2.1.1 and Appendix G, Small Kana Mappings). Chrome 147 does not support the value,
/// so this follows the specification alone.
fn full_size_kana(c: char) -> char {
    SMALL_KANA
        .binary_search_by_key(&u32::from(c), |&(small, _)| small)
        .ok()
        .and_then(|index| char::from_u32(SMALL_KANA[index].1))
        .unwrap_or(c)
}

/// `math-auto` (MathML Core, §4.2): a text of exactly one character in the "Original" column of the C.1 italic
/// mappings becomes the italic character; any other text is unchanged (fixture: `xy`, `x `, ` x` stay as they are).
/// The callers pass one text node at a time, which is the unit Chrome applies the rule to (capture 1, part D), and they
/// pass it before white-space collapsing. So `<mi> x </mi>` reaches this function as ` x ` and stays upright, which
/// is what Chrome shows under `white-space: normal` (capture 6, part C: ` x ` renders as an upright `x`, `x` alone as
/// `𝑥`).
fn math_auto(text: &str) -> String {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => {
            let code = u32::from(c);
            find(MATH_ITALIC_RUNS, code, |&(first, last, _)| (first, last))
                .and_then(|&(first, _, italic)| char::from_u32(italic + (code - first)))
                .unwrap_or(c)
                .to_string()
        }
        _ => text.to_owned(),
    }
}

/// Appends the full uppercase mapping of `c`: `SpecialCasing.txt`'s unconditional mappings, then the simple one.
///
/// Georgian Mkhedruli and Mtavruli letters become Mkhedruli, as in Chrome (fixture case `scripts`; capture 3, part B),
/// although `UnicodeData.txt` maps Mkhedruli to Mtavruli. Mkhedruli is its own lowercase and Mtavruli lowercases to
/// it, so the lowercase mapping gives that letter.
fn push_uppercase(out: &mut String, c: char) {
    if in_ranges(GEORGIAN_MKHEDRULI_AND_MTAVRULI, c) {
        out.push(simple_lowercase(c));
        return;
    }
    match SPECIAL_UPPERCASE.binary_search_by_key(&u32::from(c), |&(code, _)| code) {
        Ok(index) => out.push_str(SPECIAL_UPPERCASE[index].1),
        Err(_) => out.push(simple_uppercase(c)),
    }
}

/// Georgian Mkhedruli (U+10D0 to U+10FA, U+10FD to U+10FF) and Mtavruli (U+1C90 to U+1CBA, U+1CBD to U+1CBF), the
/// case pairs of `UnicodeData.txt` 16.0 between the two scripts.
const GEORGIAN_MKHEDRULI_AND_MTAVRULI: &[(u32, u32)] = &[
    (0x10D0, 0x10FA),
    (0x10FD, 0x10FF),
    (0x1C90, 0x1CBA),
    (0x1CBD, 0x1CBF),
];

/// The simple uppercase mapping of `UnicodeData.txt` 16.0 (field 12).
fn simple_uppercase(c: char) -> char {
    case_run_mapping(UPPERCASE_RUNS, c)
}

/// The simple lowercase mapping of `UnicodeData.txt` 16.0 (field 13).
fn simple_lowercase(c: char) -> char {
    case_run_mapping(LOWERCASE_RUNS, c)
}

/// Looks `c` up in a table of case runs `(first, last, stride, delta)`: every `stride`-th code point from `first` to
/// `last` maps to itself plus `delta`, and no other code point in that range has a mapping.
fn case_run_mapping(runs: &[(u32, u32, u32, i32)], c: char) -> char {
    let code = u32::from(c);
    match find(runs, code, |&(first, last, _, _)| (first, last)) {
        Some(&(first, _, stride, delta)) if (code - first) % stride == 0 => code
            .checked_add_signed(delta)
            .and_then(char::from_u32)
            .unwrap_or(c),
        _ => c,
    }
}

/// Canonical combining classes as the `SpecialCasing.txt` conditions need them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CombiningClass {
    /// Class 0 (not reordered).
    Zero,
    /// Class 230 (above).
    Above,
    /// Any other class.
    Other,
}

/// The canonical combining class of `c` (`UnicodeData.txt` 16.0, field 3).
fn combining_class(c: char) -> CombiningClass {
    match find(COMBINING_CLASSES, u32::from(c), |&(first, last, _)| {
        (first, last)
    }) {
        None => CombiningClass::Zero,
        Some(&(_, _, true)) => CombiningClass::Above,
        Some(_) => CombiningClass::Other,
    }
}

/// Whether `c` has an age in Unicode 16.0's `DerivedAge.txt`: an assigned character, or a private-use, surrogate or
/// noncharacter code point.
fn assigned_in_unicode_16(c: char) -> bool {
    UNICODE_16_ASSIGNED.partition_point(|&bound| bound <= u32::from(c)) % 2 == 1
}

/// Whether `c` lies in one of the sorted, disjoint inclusive `ranges`.
fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    find(ranges, u32::from(c), |&(first, last)| (first, last)).is_some()
}

/// The entry of a table sorted by disjoint inclusive ranges whose range holds `code`.
fn find<T>(table: &[T], code: u32, range: impl Fn(&T) -> (u32, u32)) -> Option<&T> {
    table
        .binary_search_by(|entry| {
            let (first, last) = range(entry);
            if last < code {
                Ordering::Less
            } else if first > code {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .ok()
        .map(|index| &table[index])
}

// Generated tables. `tools/unicode/gen_transform_tables.py` writes them from the Unicode 16.0 data files
// (`UnicodeData.txt`, `SpecialCasing.txt`, `DerivedCoreProperties.txt`, `PropList.txt`, `DerivedAge.txt`) alone, and
// checks every case run against `UnicodeData.txt` for all code points.

/// Simple uppercase mappings, `UnicodeData.txt` 16.0 field 12, as `(first, last, stride, delta)` runs
/// (see [`case_run_mapping`]).
#[rustfmt::skip]
const UPPERCASE_RUNS: &[(u32, u32, u32, i32)] = &[
    (0x0061, 0x007A, 1, -32), (0x00B5, 0x00B5, 1, 743), (0x00E0, 0x00F6, 1, -32),
    (0x00F8, 0x00FE, 1, -32), (0x00FF, 0x00FF, 1, 121), (0x0101, 0x012F, 2, -1),
    (0x0131, 0x0131, 1, -232), (0x0133, 0x0137, 2, -1), (0x013A, 0x0148, 2, -1),
    (0x014B, 0x0177, 2, -1), (0x017A, 0x017E, 2, -1), (0x017F, 0x017F, 1, -300),
    (0x0180, 0x0180, 1, 195), (0x0183, 0x0185, 2, -1), (0x0188, 0x0188, 1, -1),
    (0x018C, 0x018C, 1, -1), (0x0192, 0x0192, 1, -1), (0x0195, 0x0195, 1, 97),
    (0x0199, 0x0199, 1, -1), (0x019A, 0x019A, 1, 163), (0x019B, 0x019B, 1, 42561),
    (0x019E, 0x019E, 1, 130), (0x01A1, 0x01A5, 2, -1), (0x01A8, 0x01A8, 1, -1),
    (0x01AD, 0x01AD, 1, -1), (0x01B0, 0x01B0, 1, -1), (0x01B4, 0x01B6, 2, -1),
    (0x01B9, 0x01B9, 1, -1), (0x01BD, 0x01BD, 1, -1), (0x01BF, 0x01BF, 1, 56),
    (0x01C5, 0x01C5, 1, -1), (0x01C6, 0x01C6, 1, -2), (0x01C8, 0x01C8, 1, -1),
    (0x01C9, 0x01C9, 1, -2), (0x01CB, 0x01CB, 1, -1), (0x01CC, 0x01CC, 1, -2),
    (0x01CE, 0x01DC, 2, -1), (0x01DD, 0x01DD, 1, -79), (0x01DF, 0x01EF, 2, -1),
    (0x01F2, 0x01F2, 1, -1), (0x01F3, 0x01F3, 1, -2), (0x01F5, 0x01F5, 1, -1),
    (0x01F9, 0x021F, 2, -1), (0x0223, 0x0233, 2, -1), (0x023C, 0x023C, 1, -1),
    (0x023F, 0x0240, 1, 10815), (0x0242, 0x0242, 1, -1), (0x0247, 0x024F, 2, -1),
    (0x0250, 0x0250, 1, 10783), (0x0251, 0x0251, 1, 10780), (0x0252, 0x0252, 1, 10782),
    (0x0253, 0x0253, 1, -210), (0x0254, 0x0254, 1, -206), (0x0256, 0x0257, 1, -205),
    (0x0259, 0x0259, 1, -202), (0x025B, 0x025B, 1, -203), (0x025C, 0x025C, 1, 42319),
    (0x0260, 0x0260, 1, -205), (0x0261, 0x0261, 1, 42315), (0x0263, 0x0263, 1, -207),
    (0x0264, 0x0264, 1, 42343), (0x0265, 0x0265, 1, 42280), (0x0266, 0x0266, 1, 42308),
    (0x0268, 0x0268, 1, -209), (0x0269, 0x0269, 1, -211), (0x026A, 0x026A, 1, 42308),
    (0x026B, 0x026B, 1, 10743), (0x026C, 0x026C, 1, 42305), (0x026F, 0x026F, 1, -211),
    (0x0271, 0x0271, 1, 10749), (0x0272, 0x0272, 1, -213), (0x0275, 0x0275, 1, -214),
    (0x027D, 0x027D, 1, 10727), (0x0280, 0x0280, 1, -218), (0x0282, 0x0282, 1, 42307),
    (0x0283, 0x0283, 1, -218), (0x0287, 0x0287, 1, 42282), (0x0288, 0x0288, 1, -218),
    (0x0289, 0x0289, 1, -69), (0x028A, 0x028B, 1, -217), (0x028C, 0x028C, 1, -71),
    (0x0292, 0x0292, 1, -219), (0x029D, 0x029D, 1, 42261), (0x029E, 0x029E, 1, 42258),
    (0x0345, 0x0345, 1, 84), (0x0371, 0x0373, 2, -1), (0x0377, 0x0377, 1, -1),
    (0x037B, 0x037D, 1, 130), (0x03AC, 0x03AC, 1, -38), (0x03AD, 0x03AF, 1, -37),
    (0x03B1, 0x03C1, 1, -32), (0x03C2, 0x03C2, 1, -31), (0x03C3, 0x03CB, 1, -32),
    (0x03CC, 0x03CC, 1, -64), (0x03CD, 0x03CE, 1, -63), (0x03D0, 0x03D0, 1, -62),
    (0x03D1, 0x03D1, 1, -57), (0x03D5, 0x03D5, 1, -47), (0x03D6, 0x03D6, 1, -54),
    (0x03D7, 0x03D7, 1, -8), (0x03D9, 0x03EF, 2, -1), (0x03F0, 0x03F0, 1, -86),
    (0x03F1, 0x03F1, 1, -80), (0x03F2, 0x03F2, 1, 7), (0x03F3, 0x03F3, 1, -116),
    (0x03F5, 0x03F5, 1, -96), (0x03F8, 0x03F8, 1, -1), (0x03FB, 0x03FB, 1, -1),
    (0x0430, 0x044F, 1, -32), (0x0450, 0x045F, 1, -80), (0x0461, 0x0481, 2, -1),
    (0x048B, 0x04BF, 2, -1), (0x04C2, 0x04CE, 2, -1), (0x04CF, 0x04CF, 1, -15),
    (0x04D1, 0x052F, 2, -1), (0x0561, 0x0586, 1, -48), (0x10D0, 0x10FA, 1, 3008),
    (0x10FD, 0x10FF, 1, 3008), (0x13F8, 0x13FD, 1, -8), (0x1C80, 0x1C80, 1, -6254),
    (0x1C81, 0x1C81, 1, -6253), (0x1C82, 0x1C82, 1, -6244), (0x1C83, 0x1C84, 1, -6242),
    (0x1C85, 0x1C85, 1, -6243), (0x1C86, 0x1C86, 1, -6236), (0x1C87, 0x1C87, 1, -6181),
    (0x1C88, 0x1C88, 1, 35266), (0x1C8A, 0x1C8A, 1, -1), (0x1D79, 0x1D79, 1, 35332),
    (0x1D7D, 0x1D7D, 1, 3814), (0x1D8E, 0x1D8E, 1, 35384), (0x1E01, 0x1E95, 2, -1),
    (0x1E9B, 0x1E9B, 1, -59), (0x1EA1, 0x1EFF, 2, -1), (0x1F00, 0x1F07, 1, 8),
    (0x1F10, 0x1F15, 1, 8), (0x1F20, 0x1F27, 1, 8), (0x1F30, 0x1F37, 1, 8),
    (0x1F40, 0x1F45, 1, 8), (0x1F51, 0x1F57, 2, 8), (0x1F60, 0x1F67, 1, 8),
    (0x1F70, 0x1F71, 1, 74), (0x1F72, 0x1F75, 1, 86), (0x1F76, 0x1F77, 1, 100),
    (0x1F78, 0x1F79, 1, 128), (0x1F7A, 0x1F7B, 1, 112), (0x1F7C, 0x1F7D, 1, 126),
    (0x1F80, 0x1F87, 1, 8), (0x1F90, 0x1F97, 1, 8), (0x1FA0, 0x1FA7, 1, 8),
    (0x1FB0, 0x1FB1, 1, 8), (0x1FB3, 0x1FB3, 1, 9), (0x1FBE, 0x1FBE, 1, -7205),
    (0x1FC3, 0x1FC3, 1, 9), (0x1FD0, 0x1FD1, 1, 8), (0x1FE0, 0x1FE1, 1, 8),
    (0x1FE5, 0x1FE5, 1, 7), (0x1FF3, 0x1FF3, 1, 9), (0x214E, 0x214E, 1, -28),
    (0x2170, 0x217F, 1, -16), (0x2184, 0x2184, 1, -1), (0x24D0, 0x24E9, 1, -26),
    (0x2C30, 0x2C5F, 1, -48), (0x2C61, 0x2C61, 1, -1), (0x2C65, 0x2C65, 1, -10795),
    (0x2C66, 0x2C66, 1, -10792), (0x2C68, 0x2C6C, 2, -1), (0x2C73, 0x2C73, 1, -1),
    (0x2C76, 0x2C76, 1, -1), (0x2C81, 0x2CE3, 2, -1), (0x2CEC, 0x2CEE, 2, -1),
    (0x2CF3, 0x2CF3, 1, -1), (0x2D00, 0x2D25, 1, -7264), (0x2D27, 0x2D27, 1, -7264),
    (0x2D2D, 0x2D2D, 1, -7264), (0xA641, 0xA66D, 2, -1), (0xA681, 0xA69B, 2, -1),
    (0xA723, 0xA72F, 2, -1), (0xA733, 0xA76F, 2, -1), (0xA77A, 0xA77C, 2, -1),
    (0xA77F, 0xA787, 2, -1), (0xA78C, 0xA78C, 1, -1), (0xA791, 0xA793, 2, -1),
    (0xA794, 0xA794, 1, 48), (0xA797, 0xA7A9, 2, -1), (0xA7B5, 0xA7C3, 2, -1),
    (0xA7C8, 0xA7CA, 2, -1), (0xA7CD, 0xA7CD, 1, -1), (0xA7D1, 0xA7D1, 1, -1),
    (0xA7D7, 0xA7DB, 2, -1), (0xA7F6, 0xA7F6, 1, -1), (0xAB53, 0xAB53, 1, -928),
    (0xAB70, 0xABBF, 1, -38864), (0xFF41, 0xFF5A, 1, -32), (0x10428, 0x1044F, 1, -40),
    (0x104D8, 0x104FB, 1, -40), (0x10597, 0x105A1, 1, -39), (0x105A3, 0x105B1, 1, -39),
    (0x105B3, 0x105B9, 1, -39), (0x105BB, 0x105BC, 1, -39), (0x10CC0, 0x10CF2, 1, -64),
    (0x10D70, 0x10D85, 1, -32), (0x118C0, 0x118DF, 1, -32), (0x16E60, 0x16E7F, 1, -32),
    (0x1E922, 0x1E943, 1, -34),
];

/// Simple lowercase mappings, `UnicodeData.txt` 16.0 field 13, as `(first, last, stride, delta)` runs
/// (see [`case_run_mapping`]).
#[rustfmt::skip]
const LOWERCASE_RUNS: &[(u32, u32, u32, i32)] = &[
    (0x0041, 0x005A, 1, 32), (0x00C0, 0x00D6, 1, 32), (0x00D8, 0x00DE, 1, 32),
    (0x0100, 0x012E, 2, 1), (0x0130, 0x0130, 1, -199), (0x0132, 0x0136, 2, 1),
    (0x0139, 0x0147, 2, 1), (0x014A, 0x0176, 2, 1), (0x0178, 0x0178, 1, -121),
    (0x0179, 0x017D, 2, 1), (0x0181, 0x0181, 1, 210), (0x0182, 0x0184, 2, 1),
    (0x0186, 0x0186, 1, 206), (0x0187, 0x0187, 1, 1), (0x0189, 0x018A, 1, 205),
    (0x018B, 0x018B, 1, 1), (0x018E, 0x018E, 1, 79), (0x018F, 0x018F, 1, 202),
    (0x0190, 0x0190, 1, 203), (0x0191, 0x0191, 1, 1), (0x0193, 0x0193, 1, 205),
    (0x0194, 0x0194, 1, 207), (0x0196, 0x0196, 1, 211), (0x0197, 0x0197, 1, 209),
    (0x0198, 0x0198, 1, 1), (0x019C, 0x019C, 1, 211), (0x019D, 0x019D, 1, 213),
    (0x019F, 0x019F, 1, 214), (0x01A0, 0x01A4, 2, 1), (0x01A6, 0x01A6, 1, 218),
    (0x01A7, 0x01A7, 1, 1), (0x01A9, 0x01A9, 1, 218), (0x01AC, 0x01AC, 1, 1),
    (0x01AE, 0x01AE, 1, 218), (0x01AF, 0x01AF, 1, 1), (0x01B1, 0x01B2, 1, 217),
    (0x01B3, 0x01B5, 2, 1), (0x01B7, 0x01B7, 1, 219), (0x01B8, 0x01B8, 1, 1),
    (0x01BC, 0x01BC, 1, 1), (0x01C4, 0x01C4, 1, 2), (0x01C5, 0x01C5, 1, 1),
    (0x01C7, 0x01C7, 1, 2), (0x01C8, 0x01C8, 1, 1), (0x01CA, 0x01CA, 1, 2),
    (0x01CB, 0x01DB, 2, 1), (0x01DE, 0x01EE, 2, 1), (0x01F1, 0x01F1, 1, 2),
    (0x01F2, 0x01F4, 2, 1), (0x01F6, 0x01F6, 1, -97), (0x01F7, 0x01F7, 1, -56),
    (0x01F8, 0x021E, 2, 1), (0x0220, 0x0220, 1, -130), (0x0222, 0x0232, 2, 1),
    (0x023A, 0x023A, 1, 10795), (0x023B, 0x023B, 1, 1), (0x023D, 0x023D, 1, -163),
    (0x023E, 0x023E, 1, 10792), (0x0241, 0x0241, 1, 1), (0x0243, 0x0243, 1, -195),
    (0x0244, 0x0244, 1, 69), (0x0245, 0x0245, 1, 71), (0x0246, 0x024E, 2, 1),
    (0x0370, 0x0372, 2, 1), (0x0376, 0x0376, 1, 1), (0x037F, 0x037F, 1, 116),
    (0x0386, 0x0386, 1, 38), (0x0388, 0x038A, 1, 37), (0x038C, 0x038C, 1, 64),
    (0x038E, 0x038F, 1, 63), (0x0391, 0x03A1, 1, 32), (0x03A3, 0x03AB, 1, 32),
    (0x03CF, 0x03CF, 1, 8), (0x03D8, 0x03EE, 2, 1), (0x03F4, 0x03F4, 1, -60),
    (0x03F7, 0x03F7, 1, 1), (0x03F9, 0x03F9, 1, -7), (0x03FA, 0x03FA, 1, 1),
    (0x03FD, 0x03FF, 1, -130), (0x0400, 0x040F, 1, 80), (0x0410, 0x042F, 1, 32),
    (0x0460, 0x0480, 2, 1), (0x048A, 0x04BE, 2, 1), (0x04C0, 0x04C0, 1, 15),
    (0x04C1, 0x04CD, 2, 1), (0x04D0, 0x052E, 2, 1), (0x0531, 0x0556, 1, 48),
    (0x10A0, 0x10C5, 1, 7264), (0x10C7, 0x10C7, 1, 7264), (0x10CD, 0x10CD, 1, 7264),
    (0x13A0, 0x13EF, 1, 38864), (0x13F0, 0x13F5, 1, 8), (0x1C89, 0x1C89, 1, 1),
    (0x1C90, 0x1CBA, 1, -3008), (0x1CBD, 0x1CBF, 1, -3008), (0x1E00, 0x1E94, 2, 1),
    (0x1E9E, 0x1E9E, 1, -7615), (0x1EA0, 0x1EFE, 2, 1), (0x1F08, 0x1F0F, 1, -8),
    (0x1F18, 0x1F1D, 1, -8), (0x1F28, 0x1F2F, 1, -8), (0x1F38, 0x1F3F, 1, -8),
    (0x1F48, 0x1F4D, 1, -8), (0x1F59, 0x1F5F, 2, -8), (0x1F68, 0x1F6F, 1, -8),
    (0x1F88, 0x1F8F, 1, -8), (0x1F98, 0x1F9F, 1, -8), (0x1FA8, 0x1FAF, 1, -8),
    (0x1FB8, 0x1FB9, 1, -8), (0x1FBA, 0x1FBB, 1, -74), (0x1FBC, 0x1FBC, 1, -9),
    (0x1FC8, 0x1FCB, 1, -86), (0x1FCC, 0x1FCC, 1, -9), (0x1FD8, 0x1FD9, 1, -8),
    (0x1FDA, 0x1FDB, 1, -100), (0x1FE8, 0x1FE9, 1, -8), (0x1FEA, 0x1FEB, 1, -112),
    (0x1FEC, 0x1FEC, 1, -7), (0x1FF8, 0x1FF9, 1, -128), (0x1FFA, 0x1FFB, 1, -126),
    (0x1FFC, 0x1FFC, 1, -9), (0x2126, 0x2126, 1, -7517), (0x212A, 0x212A, 1, -8383),
    (0x212B, 0x212B, 1, -8262), (0x2132, 0x2132, 1, 28), (0x2160, 0x216F, 1, 16),
    (0x2183, 0x2183, 1, 1), (0x24B6, 0x24CF, 1, 26), (0x2C00, 0x2C2F, 1, 48),
    (0x2C60, 0x2C60, 1, 1), (0x2C62, 0x2C62, 1, -10743), (0x2C63, 0x2C63, 1, -3814),
    (0x2C64, 0x2C64, 1, -10727), (0x2C67, 0x2C6B, 2, 1), (0x2C6D, 0x2C6D, 1, -10780),
    (0x2C6E, 0x2C6E, 1, -10749), (0x2C6F, 0x2C6F, 1, -10783), (0x2C70, 0x2C70, 1, -10782),
    (0x2C72, 0x2C72, 1, 1), (0x2C75, 0x2C75, 1, 1), (0x2C7E, 0x2C7F, 1, -10815),
    (0x2C80, 0x2CE2, 2, 1), (0x2CEB, 0x2CED, 2, 1), (0x2CF2, 0x2CF2, 1, 1),
    (0xA640, 0xA66C, 2, 1), (0xA680, 0xA69A, 2, 1), (0xA722, 0xA72E, 2, 1),
    (0xA732, 0xA76E, 2, 1), (0xA779, 0xA77B, 2, 1), (0xA77D, 0xA77D, 1, -35332),
    (0xA77E, 0xA786, 2, 1), (0xA78B, 0xA78B, 1, 1), (0xA78D, 0xA78D, 1, -42280),
    (0xA790, 0xA792, 2, 1), (0xA796, 0xA7A8, 2, 1), (0xA7AA, 0xA7AA, 1, -42308),
    (0xA7AB, 0xA7AB, 1, -42319), (0xA7AC, 0xA7AC, 1, -42315), (0xA7AD, 0xA7AD, 1, -42305),
    (0xA7AE, 0xA7AE, 1, -42308), (0xA7B0, 0xA7B0, 1, -42258), (0xA7B1, 0xA7B1, 1, -42282),
    (0xA7B2, 0xA7B2, 1, -42261), (0xA7B3, 0xA7B3, 1, 928), (0xA7B4, 0xA7C2, 2, 1),
    (0xA7C4, 0xA7C4, 1, -48), (0xA7C5, 0xA7C5, 1, -42307), (0xA7C6, 0xA7C6, 1, -35384),
    (0xA7C7, 0xA7C9, 2, 1), (0xA7CB, 0xA7CB, 1, -42343), (0xA7CC, 0xA7CC, 1, 1),
    (0xA7D0, 0xA7D0, 1, 1), (0xA7D6, 0xA7DA, 2, 1), (0xA7DC, 0xA7DC, 1, -42561),
    (0xA7F5, 0xA7F5, 1, 1), (0xFF21, 0xFF3A, 1, 32), (0x10400, 0x10427, 1, 40),
    (0x104B0, 0x104D3, 1, 40), (0x10570, 0x1057A, 1, 39), (0x1057C, 0x1058A, 1, 39),
    (0x1058C, 0x10592, 1, 39), (0x10594, 0x10595, 1, 39), (0x10C80, 0x10CB2, 1, 64),
    (0x10D50, 0x10D65, 1, 32), (0x118A0, 0x118BF, 1, 32), (0x16E40, 0x16E5F, 1, 32),
    (0x1E900, 0x1E921, 1, 34),
];

/// Code points whose simple titlecase mapping (`UnicodeData.txt` 16.0 field 14) differs from the simple
/// uppercase one, as `(first, last, titlecase)`; `None` means the character is its own titlecase.
#[rustfmt::skip]
const TITLECASE_EXCEPTIONS: &[(u32, u32, Option<char>)] = &[
    (0x01C4, 0x01C4, Some('\u{1C5}')), (0x01C5, 0x01C5, None), (0x01C6, 0x01C6, Some('\u{1C5}')),
    (0x01C7, 0x01C7, Some('\u{1C8}')), (0x01C8, 0x01C8, None), (0x01C9, 0x01C9, Some('\u{1C8}')),
    (0x01CA, 0x01CA, Some('\u{1CB}')), (0x01CB, 0x01CB, None), (0x01CC, 0x01CC, Some('\u{1CB}')),
    (0x01F1, 0x01F1, Some('\u{1F2}')), (0x01F2, 0x01F2, None), (0x01F3, 0x01F3, Some('\u{1F2}')),
    (0x10D0, 0x10FA, None), (0x10FD, 0x10FF, None),
];

/// Unconditional full uppercase mappings of `SpecialCasing.txt` 16.0 that differ from the simple ones,
/// sorted by code point.
#[rustfmt::skip]
const SPECIAL_UPPERCASE: &[(u32, &str)] = &[
    (0x00DF, "SS"), (0x0149, "\u{2BC}N"), (0x01F0, "J\u{30C}"),
    (0x0390, "\u{399}\u{308}\u{301}"), (0x03B0, "\u{3A5}\u{308}\u{301}"), (0x0587, "\u{535}\u{552}"),
    (0x1E96, "H\u{331}"), (0x1E97, "T\u{308}"), (0x1E98, "W\u{30A}"),
    (0x1E99, "Y\u{30A}"), (0x1E9A, "A\u{2BE}"), (0x1F50, "\u{3A5}\u{313}"),
    (0x1F52, "\u{3A5}\u{313}\u{300}"), (0x1F54, "\u{3A5}\u{313}\u{301}"), (0x1F56, "\u{3A5}\u{313}\u{342}"),
    (0x1F80, "\u{1F08}\u{399}"), (0x1F81, "\u{1F09}\u{399}"), (0x1F82, "\u{1F0A}\u{399}"),
    (0x1F83, "\u{1F0B}\u{399}"), (0x1F84, "\u{1F0C}\u{399}"), (0x1F85, "\u{1F0D}\u{399}"),
    (0x1F86, "\u{1F0E}\u{399}"), (0x1F87, "\u{1F0F}\u{399}"), (0x1F88, "\u{1F08}\u{399}"),
    (0x1F89, "\u{1F09}\u{399}"), (0x1F8A, "\u{1F0A}\u{399}"), (0x1F8B, "\u{1F0B}\u{399}"),
    (0x1F8C, "\u{1F0C}\u{399}"), (0x1F8D, "\u{1F0D}\u{399}"), (0x1F8E, "\u{1F0E}\u{399}"),
    (0x1F8F, "\u{1F0F}\u{399}"), (0x1F90, "\u{1F28}\u{399}"), (0x1F91, "\u{1F29}\u{399}"),
    (0x1F92, "\u{1F2A}\u{399}"), (0x1F93, "\u{1F2B}\u{399}"), (0x1F94, "\u{1F2C}\u{399}"),
    (0x1F95, "\u{1F2D}\u{399}"), (0x1F96, "\u{1F2E}\u{399}"), (0x1F97, "\u{1F2F}\u{399}"),
    (0x1F98, "\u{1F28}\u{399}"), (0x1F99, "\u{1F29}\u{399}"), (0x1F9A, "\u{1F2A}\u{399}"),
    (0x1F9B, "\u{1F2B}\u{399}"), (0x1F9C, "\u{1F2C}\u{399}"), (0x1F9D, "\u{1F2D}\u{399}"),
    (0x1F9E, "\u{1F2E}\u{399}"), (0x1F9F, "\u{1F2F}\u{399}"), (0x1FA0, "\u{1F68}\u{399}"),
    (0x1FA1, "\u{1F69}\u{399}"), (0x1FA2, "\u{1F6A}\u{399}"), (0x1FA3, "\u{1F6B}\u{399}"),
    (0x1FA4, "\u{1F6C}\u{399}"), (0x1FA5, "\u{1F6D}\u{399}"), (0x1FA6, "\u{1F6E}\u{399}"),
    (0x1FA7, "\u{1F6F}\u{399}"), (0x1FA8, "\u{1F68}\u{399}"), (0x1FA9, "\u{1F69}\u{399}"),
    (0x1FAA, "\u{1F6A}\u{399}"), (0x1FAB, "\u{1F6B}\u{399}"), (0x1FAC, "\u{1F6C}\u{399}"),
    (0x1FAD, "\u{1F6D}\u{399}"), (0x1FAE, "\u{1F6E}\u{399}"), (0x1FAF, "\u{1F6F}\u{399}"),
    (0x1FB2, "\u{1FBA}\u{399}"), (0x1FB3, "\u{391}\u{399}"), (0x1FB4, "\u{386}\u{399}"),
    (0x1FB6, "\u{391}\u{342}"), (0x1FB7, "\u{391}\u{342}\u{399}"), (0x1FBC, "\u{391}\u{399}"),
    (0x1FC2, "\u{1FCA}\u{399}"), (0x1FC3, "\u{397}\u{399}"), (0x1FC4, "\u{389}\u{399}"),
    (0x1FC6, "\u{397}\u{342}"), (0x1FC7, "\u{397}\u{342}\u{399}"), (0x1FCC, "\u{397}\u{399}"),
    (0x1FD2, "\u{399}\u{308}\u{300}"), (0x1FD3, "\u{399}\u{308}\u{301}"), (0x1FD6, "\u{399}\u{342}"),
    (0x1FD7, "\u{399}\u{308}\u{342}"), (0x1FE2, "\u{3A5}\u{308}\u{300}"), (0x1FE3, "\u{3A5}\u{308}\u{301}"),
    (0x1FE4, "\u{3A1}\u{313}"), (0x1FE6, "\u{3A5}\u{342}"), (0x1FE7, "\u{3A5}\u{308}\u{342}"),
    (0x1FF2, "\u{1FFA}\u{399}"), (0x1FF3, "\u{3A9}\u{399}"), (0x1FF4, "\u{38F}\u{399}"),
    (0x1FF6, "\u{3A9}\u{342}"), (0x1FF7, "\u{3A9}\u{342}\u{399}"), (0x1FFC, "\u{3A9}\u{399}"),
    (0xFB00, "FF"), (0xFB01, "FI"), (0xFB02, "FL"),
    (0xFB03, "FFI"), (0xFB04, "FFL"), (0xFB05, "ST"),
    (0xFB06, "ST"), (0xFB13, "\u{544}\u{546}"), (0xFB14, "\u{544}\u{535}"),
    (0xFB15, "\u{544}\u{53B}"), (0xFB16, "\u{54E}\u{546}"), (0xFB17, "\u{544}\u{53D}"),
];

/// The `Cased` property, `DerivedCoreProperties.txt` 16.0, as inclusive ranges.
#[rustfmt::skip]
const CASED: &[(u32, u32)] = &[
    (0x0041, 0x005A), (0x0061, 0x007A), (0x00AA, 0x00AA), (0x00B5, 0x00B5), (0x00BA, 0x00BA),
    (0x00C0, 0x00D6), (0x00D8, 0x00F6), (0x00F8, 0x01BA), (0x01BC, 0x01BF), (0x01C4, 0x0293),
    (0x0295, 0x02B8), (0x02C0, 0x02C1), (0x02E0, 0x02E4), (0x0345, 0x0345), (0x0370, 0x0373),
    (0x0376, 0x0377), (0x037A, 0x037D), (0x037F, 0x037F), (0x0386, 0x0386), (0x0388, 0x038A),
    (0x038C, 0x038C), (0x038E, 0x03A1), (0x03A3, 0x03F5), (0x03F7, 0x0481), (0x048A, 0x052F),
    (0x0531, 0x0556), (0x0560, 0x0588), (0x10A0, 0x10C5), (0x10C7, 0x10C7), (0x10CD, 0x10CD),
    (0x10D0, 0x10FA), (0x10FC, 0x10FF), (0x13A0, 0x13F5), (0x13F8, 0x13FD), (0x1C80, 0x1C8A),
    (0x1C90, 0x1CBA), (0x1CBD, 0x1CBF), (0x1D00, 0x1DBF), (0x1E00, 0x1F15), (0x1F18, 0x1F1D),
    (0x1F20, 0x1F45), (0x1F48, 0x1F4D), (0x1F50, 0x1F57), (0x1F59, 0x1F59), (0x1F5B, 0x1F5B),
    (0x1F5D, 0x1F5D), (0x1F5F, 0x1F7D), (0x1F80, 0x1FB4), (0x1FB6, 0x1FBC), (0x1FBE, 0x1FBE),
    (0x1FC2, 0x1FC4), (0x1FC6, 0x1FCC), (0x1FD0, 0x1FD3), (0x1FD6, 0x1FDB), (0x1FE0, 0x1FEC),
    (0x1FF2, 0x1FF4), (0x1FF6, 0x1FFC), (0x2071, 0x2071), (0x207F, 0x207F), (0x2090, 0x209C),
    (0x2102, 0x2102), (0x2107, 0x2107), (0x210A, 0x2113), (0x2115, 0x2115), (0x2119, 0x211D),
    (0x2124, 0x2124), (0x2126, 0x2126), (0x2128, 0x2128), (0x212A, 0x212D), (0x212F, 0x2134),
    (0x2139, 0x2139), (0x213C, 0x213F), (0x2145, 0x2149), (0x214E, 0x214E), (0x2160, 0x217F),
    (0x2183, 0x2184), (0x24B6, 0x24E9), (0x2C00, 0x2CE4), (0x2CEB, 0x2CEE), (0x2CF2, 0x2CF3),
    (0x2D00, 0x2D25), (0x2D27, 0x2D27), (0x2D2D, 0x2D2D), (0xA640, 0xA66D), (0xA680, 0xA69D),
    (0xA722, 0xA787), (0xA78B, 0xA78E), (0xA790, 0xA7CD), (0xA7D0, 0xA7D1), (0xA7D3, 0xA7D3),
    (0xA7D5, 0xA7DC), (0xA7F2, 0xA7F6), (0xA7F8, 0xA7FA), (0xAB30, 0xAB5A), (0xAB5C, 0xAB69),
    (0xAB70, 0xABBF), (0xFB00, 0xFB06), (0xFB13, 0xFB17), (0xFF21, 0xFF3A), (0xFF41, 0xFF5A),
    (0x10400, 0x1044F), (0x104B0, 0x104D3), (0x104D8, 0x104FB), (0x10570, 0x1057A), (0x1057C, 0x1058A),
    (0x1058C, 0x10592), (0x10594, 0x10595), (0x10597, 0x105A1), (0x105A3, 0x105B1), (0x105B3, 0x105B9),
    (0x105BB, 0x105BC), (0x10780, 0x10780), (0x10783, 0x10785), (0x10787, 0x107B0), (0x107B2, 0x107BA),
    (0x10C80, 0x10CB2), (0x10CC0, 0x10CF2), (0x10D50, 0x10D65), (0x10D70, 0x10D85), (0x118A0, 0x118DF),
    (0x16E40, 0x16E7F), (0x1D400, 0x1D454), (0x1D456, 0x1D49C), (0x1D49E, 0x1D49F), (0x1D4A2, 0x1D4A2),
    (0x1D4A5, 0x1D4A6), (0x1D4A9, 0x1D4AC), (0x1D4AE, 0x1D4B9), (0x1D4BB, 0x1D4BB), (0x1D4BD, 0x1D4C3),
    (0x1D4C5, 0x1D505), (0x1D507, 0x1D50A), (0x1D50D, 0x1D514), (0x1D516, 0x1D51C), (0x1D51E, 0x1D539),
    (0x1D53B, 0x1D53E), (0x1D540, 0x1D544), (0x1D546, 0x1D546), (0x1D54A, 0x1D550), (0x1D552, 0x1D6A5),
    (0x1D6A8, 0x1D6C0), (0x1D6C2, 0x1D6DA), (0x1D6DC, 0x1D6FA), (0x1D6FC, 0x1D714), (0x1D716, 0x1D734),
    (0x1D736, 0x1D74E), (0x1D750, 0x1D76E), (0x1D770, 0x1D788), (0x1D78A, 0x1D7A8), (0x1D7AA, 0x1D7C2),
    (0x1D7C4, 0x1D7CB), (0x1DF00, 0x1DF09), (0x1DF0B, 0x1DF1E), (0x1DF25, 0x1DF2A), (0x1E030, 0x1E06D),
    (0x1E900, 0x1E943), (0x1F130, 0x1F149), (0x1F150, 0x1F169), (0x1F170, 0x1F189),
];

/// The `Case_Ignorable` property, `DerivedCoreProperties.txt` 16.0, as inclusive ranges.
#[rustfmt::skip]
const CASE_IGNORABLE: &[(u32, u32)] = &[
    (0x0027, 0x0027), (0x002E, 0x002E), (0x003A, 0x003A), (0x005E, 0x005E), (0x0060, 0x0060),
    (0x00A8, 0x00A8), (0x00AD, 0x00AD), (0x00AF, 0x00AF), (0x00B4, 0x00B4), (0x00B7, 0x00B8),
    (0x02B0, 0x036F), (0x0374, 0x0375), (0x037A, 0x037A), (0x0384, 0x0385), (0x0387, 0x0387),
    (0x0483, 0x0489), (0x0559, 0x0559), (0x055F, 0x055F), (0x0591, 0x05BD), (0x05BF, 0x05BF),
    (0x05C1, 0x05C2), (0x05C4, 0x05C5), (0x05C7, 0x05C7), (0x05F4, 0x05F4), (0x0600, 0x0605),
    (0x0610, 0x061A), (0x061C, 0x061C), (0x0640, 0x0640), (0x064B, 0x065F), (0x0670, 0x0670),
    (0x06D6, 0x06DD), (0x06DF, 0x06E8), (0x06EA, 0x06ED), (0x070F, 0x070F), (0x0711, 0x0711),
    (0x0730, 0x074A), (0x07A6, 0x07B0), (0x07EB, 0x07F5), (0x07FA, 0x07FA), (0x07FD, 0x07FD),
    (0x0816, 0x082D), (0x0859, 0x085B), (0x0888, 0x0888), (0x0890, 0x0891), (0x0897, 0x089F),
    (0x08C9, 0x0902), (0x093A, 0x093A), (0x093C, 0x093C), (0x0941, 0x0948), (0x094D, 0x094D),
    (0x0951, 0x0957), (0x0962, 0x0963), (0x0971, 0x0971), (0x0981, 0x0981), (0x09BC, 0x09BC),
    (0x09C1, 0x09C4), (0x09CD, 0x09CD), (0x09E2, 0x09E3), (0x09FE, 0x09FE), (0x0A01, 0x0A02),
    (0x0A3C, 0x0A3C), (0x0A41, 0x0A42), (0x0A47, 0x0A48), (0x0A4B, 0x0A4D), (0x0A51, 0x0A51),
    (0x0A70, 0x0A71), (0x0A75, 0x0A75), (0x0A81, 0x0A82), (0x0ABC, 0x0ABC), (0x0AC1, 0x0AC5),
    (0x0AC7, 0x0AC8), (0x0ACD, 0x0ACD), (0x0AE2, 0x0AE3), (0x0AFA, 0x0AFF), (0x0B01, 0x0B01),
    (0x0B3C, 0x0B3C), (0x0B3F, 0x0B3F), (0x0B41, 0x0B44), (0x0B4D, 0x0B4D), (0x0B55, 0x0B56),
    (0x0B62, 0x0B63), (0x0B82, 0x0B82), (0x0BC0, 0x0BC0), (0x0BCD, 0x0BCD), (0x0C00, 0x0C00),
    (0x0C04, 0x0C04), (0x0C3C, 0x0C3C), (0x0C3E, 0x0C40), (0x0C46, 0x0C48), (0x0C4A, 0x0C4D),
    (0x0C55, 0x0C56), (0x0C62, 0x0C63), (0x0C81, 0x0C81), (0x0CBC, 0x0CBC), (0x0CBF, 0x0CBF),
    (0x0CC6, 0x0CC6), (0x0CCC, 0x0CCD), (0x0CE2, 0x0CE3), (0x0D00, 0x0D01), (0x0D3B, 0x0D3C),
    (0x0D41, 0x0D44), (0x0D4D, 0x0D4D), (0x0D62, 0x0D63), (0x0D81, 0x0D81), (0x0DCA, 0x0DCA),
    (0x0DD2, 0x0DD4), (0x0DD6, 0x0DD6), (0x0E31, 0x0E31), (0x0E34, 0x0E3A), (0x0E46, 0x0E4E),
    (0x0EB1, 0x0EB1), (0x0EB4, 0x0EBC), (0x0EC6, 0x0EC6), (0x0EC8, 0x0ECE), (0x0F18, 0x0F19),
    (0x0F35, 0x0F35), (0x0F37, 0x0F37), (0x0F39, 0x0F39), (0x0F71, 0x0F7E), (0x0F80, 0x0F84),
    (0x0F86, 0x0F87), (0x0F8D, 0x0F97), (0x0F99, 0x0FBC), (0x0FC6, 0x0FC6), (0x102D, 0x1030),
    (0x1032, 0x1037), (0x1039, 0x103A), (0x103D, 0x103E), (0x1058, 0x1059), (0x105E, 0x1060),
    (0x1071, 0x1074), (0x1082, 0x1082), (0x1085, 0x1086), (0x108D, 0x108D), (0x109D, 0x109D),
    (0x10FC, 0x10FC), (0x135D, 0x135F), (0x1712, 0x1714), (0x1732, 0x1733), (0x1752, 0x1753),
    (0x1772, 0x1773), (0x17B4, 0x17B5), (0x17B7, 0x17BD), (0x17C6, 0x17C6), (0x17C9, 0x17D3),
    (0x17D7, 0x17D7), (0x17DD, 0x17DD), (0x180B, 0x180F), (0x1843, 0x1843), (0x1885, 0x1886),
    (0x18A9, 0x18A9), (0x1920, 0x1922), (0x1927, 0x1928), (0x1932, 0x1932), (0x1939, 0x193B),
    (0x1A17, 0x1A18), (0x1A1B, 0x1A1B), (0x1A56, 0x1A56), (0x1A58, 0x1A5E), (0x1A60, 0x1A60),
    (0x1A62, 0x1A62), (0x1A65, 0x1A6C), (0x1A73, 0x1A7C), (0x1A7F, 0x1A7F), (0x1AA7, 0x1AA7),
    (0x1AB0, 0x1ACE), (0x1B00, 0x1B03), (0x1B34, 0x1B34), (0x1B36, 0x1B3A), (0x1B3C, 0x1B3C),
    (0x1B42, 0x1B42), (0x1B6B, 0x1B73), (0x1B80, 0x1B81), (0x1BA2, 0x1BA5), (0x1BA8, 0x1BA9),
    (0x1BAB, 0x1BAD), (0x1BE6, 0x1BE6), (0x1BE8, 0x1BE9), (0x1BED, 0x1BED), (0x1BEF, 0x1BF1),
    (0x1C2C, 0x1C33), (0x1C36, 0x1C37), (0x1C78, 0x1C7D), (0x1CD0, 0x1CD2), (0x1CD4, 0x1CE0),
    (0x1CE2, 0x1CE8), (0x1CED, 0x1CED), (0x1CF4, 0x1CF4), (0x1CF8, 0x1CF9), (0x1D2C, 0x1D6A),
    (0x1D78, 0x1D78), (0x1D9B, 0x1DFF), (0x1FBD, 0x1FBD), (0x1FBF, 0x1FC1), (0x1FCD, 0x1FCF),
    (0x1FDD, 0x1FDF), (0x1FED, 0x1FEF), (0x1FFD, 0x1FFE), (0x200B, 0x200F), (0x2018, 0x2019),
    (0x2024, 0x2024), (0x2027, 0x2027), (0x202A, 0x202E), (0x2060, 0x2064), (0x2066, 0x206F),
    (0x2071, 0x2071), (0x207F, 0x207F), (0x2090, 0x209C), (0x20D0, 0x20F0), (0x2C7C, 0x2C7D),
    (0x2CEF, 0x2CF1), (0x2D6F, 0x2D6F), (0x2D7F, 0x2D7F), (0x2DE0, 0x2DFF), (0x2E2F, 0x2E2F),
    (0x3005, 0x3005), (0x302A, 0x302D), (0x3031, 0x3035), (0x303B, 0x303B), (0x3099, 0x309E),
    (0x30FC, 0x30FE), (0xA015, 0xA015), (0xA4F8, 0xA4FD), (0xA60C, 0xA60C), (0xA66F, 0xA672),
    (0xA674, 0xA67D), (0xA67F, 0xA67F), (0xA69C, 0xA69F), (0xA6F0, 0xA6F1), (0xA700, 0xA721),
    (0xA770, 0xA770), (0xA788, 0xA78A), (0xA7F2, 0xA7F4), (0xA7F8, 0xA7F9), (0xA802, 0xA802),
    (0xA806, 0xA806), (0xA80B, 0xA80B), (0xA825, 0xA826), (0xA82C, 0xA82C), (0xA8C4, 0xA8C5),
    (0xA8E0, 0xA8F1), (0xA8FF, 0xA8FF), (0xA926, 0xA92D), (0xA947, 0xA951), (0xA980, 0xA982),
    (0xA9B3, 0xA9B3), (0xA9B6, 0xA9B9), (0xA9BC, 0xA9BD), (0xA9CF, 0xA9CF), (0xA9E5, 0xA9E6),
    (0xAA29, 0xAA2E), (0xAA31, 0xAA32), (0xAA35, 0xAA36), (0xAA43, 0xAA43), (0xAA4C, 0xAA4C),
    (0xAA70, 0xAA70), (0xAA7C, 0xAA7C), (0xAAB0, 0xAAB0), (0xAAB2, 0xAAB4), (0xAAB7, 0xAAB8),
    (0xAABE, 0xAABF), (0xAAC1, 0xAAC1), (0xAADD, 0xAADD), (0xAAEC, 0xAAED), (0xAAF3, 0xAAF4),
    (0xAAF6, 0xAAF6), (0xAB5B, 0xAB5F), (0xAB69, 0xAB6B), (0xABE5, 0xABE5), (0xABE8, 0xABE8),
    (0xABED, 0xABED), (0xFB1E, 0xFB1E), (0xFBB2, 0xFBC2), (0xFE00, 0xFE0F), (0xFE13, 0xFE13),
    (0xFE20, 0xFE2F), (0xFE52, 0xFE52), (0xFE55, 0xFE55), (0xFEFF, 0xFEFF), (0xFF07, 0xFF07),
    (0xFF0E, 0xFF0E), (0xFF1A, 0xFF1A), (0xFF3E, 0xFF3E), (0xFF40, 0xFF40), (0xFF70, 0xFF70),
    (0xFF9E, 0xFF9F), (0xFFE3, 0xFFE3), (0xFFF9, 0xFFFB), (0x101FD, 0x101FD), (0x102E0, 0x102E0),
    (0x10376, 0x1037A), (0x10780, 0x10785), (0x10787, 0x107B0), (0x107B2, 0x107BA), (0x10A01, 0x10A03),
    (0x10A05, 0x10A06), (0x10A0C, 0x10A0F), (0x10A38, 0x10A3A), (0x10A3F, 0x10A3F), (0x10AE5, 0x10AE6),
    (0x10D24, 0x10D27), (0x10D4E, 0x10D4E), (0x10D69, 0x10D6D), (0x10D6F, 0x10D6F), (0x10EAB, 0x10EAC),
    (0x10EFC, 0x10EFF), (0x10F46, 0x10F50), (0x10F82, 0x10F85), (0x11001, 0x11001), (0x11038, 0x11046),
    (0x11070, 0x11070), (0x11073, 0x11074), (0x1107F, 0x11081), (0x110B3, 0x110B6), (0x110B9, 0x110BA),
    (0x110BD, 0x110BD), (0x110C2, 0x110C2), (0x110CD, 0x110CD), (0x11100, 0x11102), (0x11127, 0x1112B),
    (0x1112D, 0x11134), (0x11173, 0x11173), (0x11180, 0x11181), (0x111B6, 0x111BE), (0x111C9, 0x111CC),
    (0x111CF, 0x111CF), (0x1122F, 0x11231), (0x11234, 0x11234), (0x11236, 0x11237), (0x1123E, 0x1123E),
    (0x11241, 0x11241), (0x112DF, 0x112DF), (0x112E3, 0x112EA), (0x11300, 0x11301), (0x1133B, 0x1133C),
    (0x11340, 0x11340), (0x11366, 0x1136C), (0x11370, 0x11374), (0x113BB, 0x113C0), (0x113CE, 0x113CE),
    (0x113D0, 0x113D0), (0x113D2, 0x113D2), (0x113E1, 0x113E2), (0x11438, 0x1143F), (0x11442, 0x11444),
    (0x11446, 0x11446), (0x1145E, 0x1145E), (0x114B3, 0x114B8), (0x114BA, 0x114BA), (0x114BF, 0x114C0),
    (0x114C2, 0x114C3), (0x115B2, 0x115B5), (0x115BC, 0x115BD), (0x115BF, 0x115C0), (0x115DC, 0x115DD),
    (0x11633, 0x1163A), (0x1163D, 0x1163D), (0x1163F, 0x11640), (0x116AB, 0x116AB), (0x116AD, 0x116AD),
    (0x116B0, 0x116B5), (0x116B7, 0x116B7), (0x1171D, 0x1171D), (0x1171F, 0x1171F), (0x11722, 0x11725),
    (0x11727, 0x1172B), (0x1182F, 0x11837), (0x11839, 0x1183A), (0x1193B, 0x1193C), (0x1193E, 0x1193E),
    (0x11943, 0x11943), (0x119D4, 0x119D7), (0x119DA, 0x119DB), (0x119E0, 0x119E0), (0x11A01, 0x11A0A),
    (0x11A33, 0x11A38), (0x11A3B, 0x11A3E), (0x11A47, 0x11A47), (0x11A51, 0x11A56), (0x11A59, 0x11A5B),
    (0x11A8A, 0x11A96), (0x11A98, 0x11A99), (0x11C30, 0x11C36), (0x11C38, 0x11C3D), (0x11C3F, 0x11C3F),
    (0x11C92, 0x11CA7), (0x11CAA, 0x11CB0), (0x11CB2, 0x11CB3), (0x11CB5, 0x11CB6), (0x11D31, 0x11D36),
    (0x11D3A, 0x11D3A), (0x11D3C, 0x11D3D), (0x11D3F, 0x11D45), (0x11D47, 0x11D47), (0x11D90, 0x11D91),
    (0x11D95, 0x11D95), (0x11D97, 0x11D97), (0x11EF3, 0x11EF4), (0x11F00, 0x11F01), (0x11F36, 0x11F3A),
    (0x11F40, 0x11F40), (0x11F42, 0x11F42), (0x11F5A, 0x11F5A), (0x13430, 0x13440), (0x13447, 0x13455),
    (0x1611E, 0x16129), (0x1612D, 0x1612F), (0x16AF0, 0x16AF4), (0x16B30, 0x16B36), (0x16B40, 0x16B43),
    (0x16D40, 0x16D42), (0x16D6B, 0x16D6C), (0x16F4F, 0x16F4F), (0x16F8F, 0x16F9F), (0x16FE0, 0x16FE1),
    (0x16FE3, 0x16FE4), (0x1AFF0, 0x1AFF3), (0x1AFF5, 0x1AFFB), (0x1AFFD, 0x1AFFE), (0x1BC9D, 0x1BC9E),
    (0x1BCA0, 0x1BCA3), (0x1CF00, 0x1CF2D), (0x1CF30, 0x1CF46), (0x1D167, 0x1D169), (0x1D173, 0x1D182),
    (0x1D185, 0x1D18B), (0x1D1AA, 0x1D1AD), (0x1D242, 0x1D244), (0x1DA00, 0x1DA36), (0x1DA3B, 0x1DA6C),
    (0x1DA75, 0x1DA75), (0x1DA84, 0x1DA84), (0x1DA9B, 0x1DA9F), (0x1DAA1, 0x1DAAF), (0x1E000, 0x1E006),
    (0x1E008, 0x1E018), (0x1E01B, 0x1E021), (0x1E023, 0x1E024), (0x1E026, 0x1E02A), (0x1E030, 0x1E06D),
    (0x1E08F, 0x1E08F), (0x1E130, 0x1E13D), (0x1E2AE, 0x1E2AE), (0x1E2EC, 0x1E2EF), (0x1E4EB, 0x1E4EF),
    (0x1E5EE, 0x1E5EF), (0x1E8D0, 0x1E8D6), (0x1E944, 0x1E94B), (0x1F3FB, 0x1F3FF), (0xE0001, 0xE0001),
    (0xE0020, 0xE007F), (0xE0100, 0xE01EF),
];

/// The characters UAX #29 (revision 45) rule WB4 passes over, Word_Break Extend, Format and ZWJ, as
/// inclusive ranges. Derived as Table 3 defines them from `DerivedCoreProperties.txt` 16.0 (Grapheme_Extend),
/// `UnicodeData.txt` 16.0 (Mc, Cf, and the names of the Emoji_Modifier characters U+1F3FB to U+1F3FF) and
/// `PropList.txt` 16.0 (Prepended_Concatenation_Mark).
#[rustfmt::skip]
const WORD_BREAK_IGNORED: &[(u32, u32)] = &[
    (0x00AD, 0x00AD), (0x0300, 0x036F), (0x0483, 0x0489), (0x0591, 0x05BD), (0x05BF, 0x05BF),
    (0x05C1, 0x05C2), (0x05C4, 0x05C5), (0x05C7, 0x05C7), (0x0610, 0x061A), (0x061C, 0x061C),
    (0x064B, 0x065F), (0x0670, 0x0670), (0x06D6, 0x06DC), (0x06DF, 0x06E4), (0x06E7, 0x06E8),
    (0x06EA, 0x06ED), (0x0711, 0x0711), (0x0730, 0x074A), (0x07A6, 0x07B0), (0x07EB, 0x07F3),
    (0x07FD, 0x07FD), (0x0816, 0x0819), (0x081B, 0x0823), (0x0825, 0x0827), (0x0829, 0x082D),
    (0x0859, 0x085B), (0x0897, 0x089F), (0x08CA, 0x08E1), (0x08E3, 0x0903), (0x093A, 0x093C),
    (0x093E, 0x094F), (0x0951, 0x0957), (0x0962, 0x0963), (0x0981, 0x0983), (0x09BC, 0x09BC),
    (0x09BE, 0x09C4), (0x09C7, 0x09C8), (0x09CB, 0x09CD), (0x09D7, 0x09D7), (0x09E2, 0x09E3),
    (0x09FE, 0x09FE), (0x0A01, 0x0A03), (0x0A3C, 0x0A3C), (0x0A3E, 0x0A42), (0x0A47, 0x0A48),
    (0x0A4B, 0x0A4D), (0x0A51, 0x0A51), (0x0A70, 0x0A71), (0x0A75, 0x0A75), (0x0A81, 0x0A83),
    (0x0ABC, 0x0ABC), (0x0ABE, 0x0AC5), (0x0AC7, 0x0AC9), (0x0ACB, 0x0ACD), (0x0AE2, 0x0AE3),
    (0x0AFA, 0x0AFF), (0x0B01, 0x0B03), (0x0B3C, 0x0B3C), (0x0B3E, 0x0B44), (0x0B47, 0x0B48),
    (0x0B4B, 0x0B4D), (0x0B55, 0x0B57), (0x0B62, 0x0B63), (0x0B82, 0x0B82), (0x0BBE, 0x0BC2),
    (0x0BC6, 0x0BC8), (0x0BCA, 0x0BCD), (0x0BD7, 0x0BD7), (0x0C00, 0x0C04), (0x0C3C, 0x0C3C),
    (0x0C3E, 0x0C44), (0x0C46, 0x0C48), (0x0C4A, 0x0C4D), (0x0C55, 0x0C56), (0x0C62, 0x0C63),
    (0x0C81, 0x0C83), (0x0CBC, 0x0CBC), (0x0CBE, 0x0CC4), (0x0CC6, 0x0CC8), (0x0CCA, 0x0CCD),
    (0x0CD5, 0x0CD6), (0x0CE2, 0x0CE3), (0x0CF3, 0x0CF3), (0x0D00, 0x0D03), (0x0D3B, 0x0D3C),
    (0x0D3E, 0x0D44), (0x0D46, 0x0D48), (0x0D4A, 0x0D4D), (0x0D57, 0x0D57), (0x0D62, 0x0D63),
    (0x0D81, 0x0D83), (0x0DCA, 0x0DCA), (0x0DCF, 0x0DD4), (0x0DD6, 0x0DD6), (0x0DD8, 0x0DDF),
    (0x0DF2, 0x0DF3), (0x0E31, 0x0E31), (0x0E34, 0x0E3A), (0x0E47, 0x0E4E), (0x0EB1, 0x0EB1),
    (0x0EB4, 0x0EBC), (0x0EC8, 0x0ECE), (0x0F18, 0x0F19), (0x0F35, 0x0F35), (0x0F37, 0x0F37),
    (0x0F39, 0x0F39), (0x0F3E, 0x0F3F), (0x0F71, 0x0F84), (0x0F86, 0x0F87), (0x0F8D, 0x0F97),
    (0x0F99, 0x0FBC), (0x0FC6, 0x0FC6), (0x102B, 0x103E), (0x1056, 0x1059), (0x105E, 0x1060),
    (0x1062, 0x1064), (0x1067, 0x106D), (0x1071, 0x1074), (0x1082, 0x108D), (0x108F, 0x108F),
    (0x109A, 0x109D), (0x135D, 0x135F), (0x1712, 0x1715), (0x1732, 0x1734), (0x1752, 0x1753),
    (0x1772, 0x1773), (0x17B4, 0x17D3), (0x17DD, 0x17DD), (0x180B, 0x180F), (0x1885, 0x1886),
    (0x18A9, 0x18A9), (0x1920, 0x192B), (0x1930, 0x193B), (0x1A17, 0x1A1B), (0x1A55, 0x1A5E),
    (0x1A60, 0x1A7C), (0x1A7F, 0x1A7F), (0x1AB0, 0x1ACE), (0x1B00, 0x1B04), (0x1B34, 0x1B44),
    (0x1B6B, 0x1B73), (0x1B80, 0x1B82), (0x1BA1, 0x1BAD), (0x1BE6, 0x1BF3), (0x1C24, 0x1C37),
    (0x1CD0, 0x1CD2), (0x1CD4, 0x1CE8), (0x1CED, 0x1CED), (0x1CF4, 0x1CF4), (0x1CF7, 0x1CF9),
    (0x1DC0, 0x1DFF), (0x200C, 0x200F), (0x202A, 0x202E), (0x2060, 0x2064), (0x2066, 0x206F),
    (0x20D0, 0x20F0), (0x2CEF, 0x2CF1), (0x2D7F, 0x2D7F), (0x2DE0, 0x2DFF), (0x302A, 0x302F),
    (0x3099, 0x309A), (0xA66F, 0xA672), (0xA674, 0xA67D), (0xA69E, 0xA69F), (0xA6F0, 0xA6F1),
    (0xA802, 0xA802), (0xA806, 0xA806), (0xA80B, 0xA80B), (0xA823, 0xA827), (0xA82C, 0xA82C),
    (0xA880, 0xA881), (0xA8B4, 0xA8C5), (0xA8E0, 0xA8F1), (0xA8FF, 0xA8FF), (0xA926, 0xA92D),
    (0xA947, 0xA953), (0xA980, 0xA983), (0xA9B3, 0xA9C0), (0xA9E5, 0xA9E5), (0xAA29, 0xAA36),
    (0xAA43, 0xAA43), (0xAA4C, 0xAA4D), (0xAA7B, 0xAA7D), (0xAAB0, 0xAAB0), (0xAAB2, 0xAAB4),
    (0xAAB7, 0xAAB8), (0xAABE, 0xAABF), (0xAAC1, 0xAAC1), (0xAAEB, 0xAAEF), (0xAAF5, 0xAAF6),
    (0xABE3, 0xABEA), (0xABEC, 0xABED), (0xFB1E, 0xFB1E), (0xFE00, 0xFE0F), (0xFE20, 0xFE2F),
    (0xFEFF, 0xFEFF), (0xFF9E, 0xFF9F), (0xFFF9, 0xFFFB), (0x101FD, 0x101FD), (0x102E0, 0x102E0),
    (0x10376, 0x1037A), (0x10A01, 0x10A03), (0x10A05, 0x10A06), (0x10A0C, 0x10A0F), (0x10A38, 0x10A3A),
    (0x10A3F, 0x10A3F), (0x10AE5, 0x10AE6), (0x10D24, 0x10D27), (0x10D69, 0x10D6D), (0x10EAB, 0x10EAC),
    (0x10EFC, 0x10EFF), (0x10F46, 0x10F50), (0x10F82, 0x10F85), (0x11000, 0x11002), (0x11038, 0x11046),
    (0x11070, 0x11070), (0x11073, 0x11074), (0x1107F, 0x11082), (0x110B0, 0x110BA), (0x110C2, 0x110C2),
    (0x11100, 0x11102), (0x11127, 0x11134), (0x11145, 0x11146), (0x11173, 0x11173), (0x11180, 0x11182),
    (0x111B3, 0x111C0), (0x111C9, 0x111CC), (0x111CE, 0x111CF), (0x1122C, 0x11237), (0x1123E, 0x1123E),
    (0x11241, 0x11241), (0x112DF, 0x112EA), (0x11300, 0x11303), (0x1133B, 0x1133C), (0x1133E, 0x11344),
    (0x11347, 0x11348), (0x1134B, 0x1134D), (0x11357, 0x11357), (0x11362, 0x11363), (0x11366, 0x1136C),
    (0x11370, 0x11374), (0x113B8, 0x113C0), (0x113C2, 0x113C2), (0x113C5, 0x113C5), (0x113C7, 0x113CA),
    (0x113CC, 0x113D0), (0x113D2, 0x113D2), (0x113E1, 0x113E2), (0x11435, 0x11446), (0x1145E, 0x1145E),
    (0x114B0, 0x114C3), (0x115AF, 0x115B5), (0x115B8, 0x115C0), (0x115DC, 0x115DD), (0x11630, 0x11640),
    (0x116AB, 0x116B7), (0x1171D, 0x1172B), (0x1182C, 0x1183A), (0x11930, 0x11935), (0x11937, 0x11938),
    (0x1193B, 0x1193E), (0x11940, 0x11940), (0x11942, 0x11943), (0x119D1, 0x119D7), (0x119DA, 0x119E0),
    (0x119E4, 0x119E4), (0x11A01, 0x11A0A), (0x11A33, 0x11A39), (0x11A3B, 0x11A3E), (0x11A47, 0x11A47),
    (0x11A51, 0x11A5B), (0x11A8A, 0x11A99), (0x11C2F, 0x11C36), (0x11C38, 0x11C3F), (0x11C92, 0x11CA7),
    (0x11CA9, 0x11CB6), (0x11D31, 0x11D36), (0x11D3A, 0x11D3A), (0x11D3C, 0x11D3D), (0x11D3F, 0x11D45),
    (0x11D47, 0x11D47), (0x11D8A, 0x11D8E), (0x11D90, 0x11D91), (0x11D93, 0x11D97), (0x11EF3, 0x11EF6),
    (0x11F00, 0x11F01), (0x11F03, 0x11F03), (0x11F34, 0x11F3A), (0x11F3E, 0x11F42), (0x11F5A, 0x11F5A),
    (0x13430, 0x13440), (0x13447, 0x13455), (0x1611E, 0x1612F), (0x16AF0, 0x16AF4), (0x16B30, 0x16B36),
    (0x16F4F, 0x16F4F), (0x16F51, 0x16F87), (0x16F8F, 0x16F92), (0x16FE4, 0x16FE4), (0x16FF0, 0x16FF1),
    (0x1BC9D, 0x1BC9E), (0x1BCA0, 0x1BCA3), (0x1CF00, 0x1CF2D), (0x1CF30, 0x1CF46), (0x1D165, 0x1D169),
    (0x1D16D, 0x1D182), (0x1D185, 0x1D18B), (0x1D1AA, 0x1D1AD), (0x1D242, 0x1D244), (0x1DA00, 0x1DA36),
    (0x1DA3B, 0x1DA6C), (0x1DA75, 0x1DA75), (0x1DA84, 0x1DA84), (0x1DA9B, 0x1DA9F), (0x1DAA1, 0x1DAAF),
    (0x1E000, 0x1E006), (0x1E008, 0x1E018), (0x1E01B, 0x1E021), (0x1E023, 0x1E024), (0x1E026, 0x1E02A),
    (0x1E08F, 0x1E08F), (0x1E130, 0x1E136), (0x1E2AE, 0x1E2AE), (0x1E2EC, 0x1E2EF), (0x1E4EC, 0x1E4EF),
    (0x1E5EE, 0x1E5EF), (0x1E8D0, 0x1E8D6), (0x1E944, 0x1E94A), (0x1F3FB, 0x1F3FF), (0xE0001, 0xE0001),
    (0xE0020, 0xE007F), (0xE0100, 0xE01EF),
];

/// The `Soft_Dotted` property, `PropList.txt` 16.0, as inclusive ranges.
#[rustfmt::skip]
const SOFT_DOTTED: &[(u32, u32)] = &[
    (0x0069, 0x006A), (0x012F, 0x012F), (0x0249, 0x0249), (0x0268, 0x0268), (0x029D, 0x029D),
    (0x02B2, 0x02B2), (0x03F3, 0x03F3), (0x0456, 0x0456), (0x0458, 0x0458), (0x1D62, 0x1D62),
    (0x1D96, 0x1D96), (0x1DA4, 0x1DA4), (0x1DA8, 0x1DA8), (0x1E2D, 0x1E2D), (0x1ECB, 0x1ECB),
    (0x2071, 0x2071), (0x2148, 0x2149), (0x2C7C, 0x2C7C), (0x1D422, 0x1D423), (0x1D456, 0x1D457),
    (0x1D48A, 0x1D48B), (0x1D4BE, 0x1D4BF), (0x1D4F2, 0x1D4F3), (0x1D526, 0x1D527), (0x1D55A, 0x1D55B),
    (0x1D58E, 0x1D58F), (0x1D5C2, 0x1D5C3), (0x1D5F6, 0x1D5F7), (0x1D62A, 0x1D62B), (0x1D65E, 0x1D65F),
    (0x1D692, 0x1D693), (0x1DF1A, 0x1DF1A), (0x1E04C, 0x1E04D), (0x1E068, 0x1E068),
];

/// Code points with a nonzero canonical combining class, `UnicodeData.txt` 16.0 field 3, as
/// `(first, last, class is 230)` ranges.
#[rustfmt::skip]
const COMBINING_CLASSES: &[(u32, u32, bool)] = &[
    (0x0300, 0x0314, true), (0x0315, 0x033C, false), (0x033D, 0x0344, true), (0x0345, 0x0345, false),
    (0x0346, 0x0346, true), (0x0347, 0x0349, false), (0x034A, 0x034C, true), (0x034D, 0x034E, false),
    (0x0350, 0x0352, true), (0x0353, 0x0356, false), (0x0357, 0x0357, true), (0x0358, 0x035A, false),
    (0x035B, 0x035B, true), (0x035C, 0x0362, false), (0x0363, 0x036F, true), (0x0483, 0x0487, true),
    (0x0591, 0x0591, false), (0x0592, 0x0595, true), (0x0596, 0x0596, false), (0x0597, 0x0599, true),
    (0x059A, 0x059B, false), (0x059C, 0x05A1, true), (0x05A2, 0x05A7, false), (0x05A8, 0x05A9, true),
    (0x05AA, 0x05AA, false), (0x05AB, 0x05AC, true), (0x05AD, 0x05AE, false), (0x05AF, 0x05AF, true),
    (0x05B0, 0x05BD, false), (0x05BF, 0x05BF, false), (0x05C1, 0x05C2, false), (0x05C4, 0x05C4, true),
    (0x05C5, 0x05C5, false), (0x05C7, 0x05C7, false), (0x0610, 0x0617, true), (0x0618, 0x061A, false),
    (0x064B, 0x0652, false), (0x0653, 0x0654, true), (0x0655, 0x0656, false), (0x0657, 0x065B, true),
    (0x065C, 0x065C, false), (0x065D, 0x065E, true), (0x065F, 0x065F, false), (0x0670, 0x0670, false),
    (0x06D6, 0x06DC, true), (0x06DF, 0x06E2, true), (0x06E3, 0x06E3, false), (0x06E4, 0x06E4, true),
    (0x06E7, 0x06E8, true), (0x06EA, 0x06EA, false), (0x06EB, 0x06EC, true), (0x06ED, 0x06ED, false),
    (0x0711, 0x0711, false), (0x0730, 0x0730, true), (0x0731, 0x0731, false), (0x0732, 0x0733, true),
    (0x0734, 0x0734, false), (0x0735, 0x0736, true), (0x0737, 0x0739, false), (0x073A, 0x073A, true),
    (0x073B, 0x073C, false), (0x073D, 0x073D, true), (0x073E, 0x073E, false), (0x073F, 0x0741, true),
    (0x0742, 0x0742, false), (0x0743, 0x0743, true), (0x0744, 0x0744, false), (0x0745, 0x0745, true),
    (0x0746, 0x0746, false), (0x0747, 0x0747, true), (0x0748, 0x0748, false), (0x0749, 0x074A, true),
    (0x07EB, 0x07F1, true), (0x07F2, 0x07F2, false), (0x07F3, 0x07F3, true), (0x07FD, 0x07FD, false),
    (0x0816, 0x0819, true), (0x081B, 0x0823, true), (0x0825, 0x0827, true), (0x0829, 0x082D, true),
    (0x0859, 0x085B, false), (0x0897, 0x0898, true), (0x0899, 0x089B, false), (0x089C, 0x089F, true),
    (0x08CA, 0x08CE, true), (0x08CF, 0x08D3, false), (0x08D4, 0x08E1, true), (0x08E3, 0x08E3, false),
    (0x08E4, 0x08E5, true), (0x08E6, 0x08E6, false), (0x08E7, 0x08E8, true), (0x08E9, 0x08E9, false),
    (0x08EA, 0x08EC, true), (0x08ED, 0x08F2, false), (0x08F3, 0x08F5, true), (0x08F6, 0x08F6, false),
    (0x08F7, 0x08F8, true), (0x08F9, 0x08FA, false), (0x08FB, 0x08FF, true), (0x093C, 0x093C, false),
    (0x094D, 0x094D, false), (0x0951, 0x0951, true), (0x0952, 0x0952, false), (0x0953, 0x0954, true),
    (0x09BC, 0x09BC, false), (0x09CD, 0x09CD, false), (0x09FE, 0x09FE, true), (0x0A3C, 0x0A3C, false),
    (0x0A4D, 0x0A4D, false), (0x0ABC, 0x0ABC, false), (0x0ACD, 0x0ACD, false), (0x0B3C, 0x0B3C, false),
    (0x0B4D, 0x0B4D, false), (0x0BCD, 0x0BCD, false), (0x0C3C, 0x0C3C, false), (0x0C4D, 0x0C4D, false),
    (0x0C55, 0x0C56, false), (0x0CBC, 0x0CBC, false), (0x0CCD, 0x0CCD, false), (0x0D3B, 0x0D3C, false),
    (0x0D4D, 0x0D4D, false), (0x0DCA, 0x0DCA, false), (0x0E38, 0x0E3A, false), (0x0E48, 0x0E4B, false),
    (0x0EB8, 0x0EBA, false), (0x0EC8, 0x0ECB, false), (0x0F18, 0x0F19, false), (0x0F35, 0x0F35, false),
    (0x0F37, 0x0F37, false), (0x0F39, 0x0F39, false), (0x0F71, 0x0F72, false), (0x0F74, 0x0F74, false),
    (0x0F7A, 0x0F7D, false), (0x0F80, 0x0F80, false), (0x0F82, 0x0F83, true), (0x0F84, 0x0F84, false),
    (0x0F86, 0x0F87, true), (0x0FC6, 0x0FC6, false), (0x1037, 0x1037, false), (0x1039, 0x103A, false),
    (0x108D, 0x108D, false), (0x135D, 0x135F, true), (0x1714, 0x1715, false), (0x1734, 0x1734, false),
    (0x17D2, 0x17D2, false), (0x17DD, 0x17DD, true), (0x18A9, 0x18A9, false), (0x1939, 0x1939, false),
    (0x193A, 0x193A, true), (0x193B, 0x193B, false), (0x1A17, 0x1A17, true), (0x1A18, 0x1A18, false),
    (0x1A60, 0x1A60, false), (0x1A75, 0x1A7C, true), (0x1A7F, 0x1A7F, false), (0x1AB0, 0x1AB4, true),
    (0x1AB5, 0x1ABA, false), (0x1ABB, 0x1ABC, true), (0x1ABD, 0x1ABD, false), (0x1ABF, 0x1AC0, false),
    (0x1AC1, 0x1AC2, true), (0x1AC3, 0x1AC4, false), (0x1AC5, 0x1AC9, true), (0x1ACA, 0x1ACA, false),
    (0x1ACB, 0x1ACE, true), (0x1B34, 0x1B34, false), (0x1B44, 0x1B44, false), (0x1B6B, 0x1B6B, true),
    (0x1B6C, 0x1B6C, false), (0x1B6D, 0x1B73, true), (0x1BAA, 0x1BAB, false), (0x1BE6, 0x1BE6, false),
    (0x1BF2, 0x1BF3, false), (0x1C37, 0x1C37, false), (0x1CD0, 0x1CD2, true), (0x1CD4, 0x1CD9, false),
    (0x1CDA, 0x1CDB, true), (0x1CDC, 0x1CDF, false), (0x1CE0, 0x1CE0, true), (0x1CE2, 0x1CE8, false),
    (0x1CED, 0x1CED, false), (0x1CF4, 0x1CF4, true), (0x1CF8, 0x1CF9, true), (0x1DC0, 0x1DC1, true),
    (0x1DC2, 0x1DC2, false), (0x1DC3, 0x1DC9, true), (0x1DCA, 0x1DCA, false), (0x1DCB, 0x1DCC, true),
    (0x1DCD, 0x1DD0, false), (0x1DD1, 0x1DF5, true), (0x1DF6, 0x1DFA, false), (0x1DFB, 0x1DFB, true),
    (0x1DFC, 0x1DFD, false), (0x1DFE, 0x1DFE, true), (0x1DFF, 0x1DFF, false), (0x20D0, 0x20D1, true),
    (0x20D2, 0x20D3, false), (0x20D4, 0x20D7, true), (0x20D8, 0x20DA, false), (0x20DB, 0x20DC, true),
    (0x20E1, 0x20E1, true), (0x20E5, 0x20E6, false), (0x20E7, 0x20E7, true), (0x20E8, 0x20E8, false),
    (0x20E9, 0x20E9, true), (0x20EA, 0x20EF, false), (0x20F0, 0x20F0, true), (0x2CEF, 0x2CF1, true),
    (0x2D7F, 0x2D7F, false), (0x2DE0, 0x2DFF, true), (0x302A, 0x302F, false), (0x3099, 0x309A, false),
    (0xA66F, 0xA66F, true), (0xA674, 0xA67D, true), (0xA69E, 0xA69F, true), (0xA6F0, 0xA6F1, true),
    (0xA806, 0xA806, false), (0xA82C, 0xA82C, false), (0xA8C4, 0xA8C4, false), (0xA8E0, 0xA8F1, true),
    (0xA92B, 0xA92D, false), (0xA953, 0xA953, false), (0xA9B3, 0xA9B3, false), (0xA9C0, 0xA9C0, false),
    (0xAAB0, 0xAAB0, true), (0xAAB2, 0xAAB3, true), (0xAAB4, 0xAAB4, false), (0xAAB7, 0xAAB8, true),
    (0xAABE, 0xAABF, true), (0xAAC1, 0xAAC1, true), (0xAAF6, 0xAAF6, false), (0xABED, 0xABED, false),
    (0xFB1E, 0xFB1E, false), (0xFE20, 0xFE26, true), (0xFE27, 0xFE2D, false), (0xFE2E, 0xFE2F, true),
    (0x101FD, 0x101FD, false), (0x102E0, 0x102E0, false), (0x10376, 0x1037A, true), (0x10A0D, 0x10A0D, false),
    (0x10A0F, 0x10A0F, true), (0x10A38, 0x10A38, true), (0x10A39, 0x10A3A, false), (0x10A3F, 0x10A3F, false),
    (0x10AE5, 0x10AE5, true), (0x10AE6, 0x10AE6, false), (0x10D24, 0x10D27, true), (0x10D69, 0x10D6D, true),
    (0x10EAB, 0x10EAC, true), (0x10EFD, 0x10EFF, false), (0x10F46, 0x10F47, false), (0x10F48, 0x10F4A, true),
    (0x10F4B, 0x10F4B, false), (0x10F4C, 0x10F4C, true), (0x10F4D, 0x10F50, false), (0x10F82, 0x10F82, true),
    (0x10F83, 0x10F83, false), (0x10F84, 0x10F84, true), (0x10F85, 0x10F85, false), (0x11046, 0x11046, false),
    (0x11070, 0x11070, false), (0x1107F, 0x1107F, false), (0x110B9, 0x110BA, false), (0x11100, 0x11102, true),
    (0x11133, 0x11134, false), (0x11173, 0x11173, false), (0x111C0, 0x111C0, false), (0x111CA, 0x111CA, false),
    (0x11235, 0x11236, false), (0x112E9, 0x112EA, false), (0x1133B, 0x1133C, false), (0x1134D, 0x1134D, false),
    (0x11366, 0x1136C, true), (0x11370, 0x11374, true), (0x113CE, 0x113D0, false), (0x11442, 0x11442, false),
    (0x11446, 0x11446, false), (0x1145E, 0x1145E, true), (0x114C2, 0x114C3, false), (0x115BF, 0x115C0, false),
    (0x1163F, 0x1163F, false), (0x116B6, 0x116B7, false), (0x1172B, 0x1172B, false), (0x11839, 0x1183A, false),
    (0x1193D, 0x1193E, false), (0x11943, 0x11943, false), (0x119E0, 0x119E0, false), (0x11A34, 0x11A34, false),
    (0x11A47, 0x11A47, false), (0x11A99, 0x11A99, false), (0x11C3F, 0x11C3F, false), (0x11D42, 0x11D42, false),
    (0x11D44, 0x11D45, false), (0x11D97, 0x11D97, false), (0x11F41, 0x11F42, false), (0x1612F, 0x1612F, false),
    (0x16AF0, 0x16AF4, false), (0x16B30, 0x16B36, true), (0x16FF0, 0x16FF1, false), (0x1BC9E, 0x1BC9E, false),
    (0x1D165, 0x1D169, false), (0x1D16D, 0x1D172, false), (0x1D17B, 0x1D182, false), (0x1D185, 0x1D189, true),
    (0x1D18A, 0x1D18B, false), (0x1D1AA, 0x1D1AD, true), (0x1D242, 0x1D244, true), (0x1E000, 0x1E006, true),
    (0x1E008, 0x1E018, true), (0x1E01B, 0x1E021, true), (0x1E023, 0x1E024, true), (0x1E026, 0x1E02A, true),
    (0x1E08F, 0x1E08F, true), (0x1E130, 0x1E136, true), (0x1E2AE, 0x1E2AE, true), (0x1E2EC, 0x1E2EF, true),
    (0x1E4EC, 0x1E4EE, false), (0x1E4EF, 0x1E4EF, true), (0x1E5EE, 0x1E5EE, true), (0x1E5EF, 0x1E5EF, false),
    (0x1E8D0, 0x1E8D6, false), (0x1E944, 0x1E949, true), (0x1E94A, 0x1E94A, false),
];

/// Greek letters (U+0370 to U+03FF, U+1F00 to U+1FFF) with a canonical decomposition in `UnicodeData.txt` 16.0
/// that starts with a letter, as `(letter, base letter, flags)`; the flags are [`GREEK_ACCENT`], [`GREEK_DIALYTIKA`] and
/// [`GREEK_YPOGEGRAMMENI`]. The one singleton is U+1FBE GREEK PROSGEGRAMMENI, which decomposes to `ι`.
#[rustfmt::skip]
const GREEK_LETTERS: &[(u32, u32, u8)] = &[
    (0x0386, 0x0391, 1), (0x0388, 0x0395, 1), (0x0389, 0x0397, 1), (0x038A, 0x0399, 1), (0x038C, 0x039F, 1),
    (0x038E, 0x03A5, 1), (0x038F, 0x03A9, 1), (0x0390, 0x03B9, 3), (0x03AA, 0x0399, 2), (0x03AB, 0x03A5, 2),
    (0x03AC, 0x03B1, 1), (0x03AD, 0x03B5, 1), (0x03AE, 0x03B7, 1), (0x03AF, 0x03B9, 1), (0x03B0, 0x03C5, 3),
    (0x03CA, 0x03B9, 2), (0x03CB, 0x03C5, 2), (0x03CC, 0x03BF, 1), (0x03CD, 0x03C5, 1), (0x03CE, 0x03C9, 1),
    (0x03D3, 0x03D2, 1), (0x03D4, 0x03D2, 2), (0x1F00, 0x03B1, 0), (0x1F01, 0x03B1, 0), (0x1F02, 0x03B1, 1),
    (0x1F03, 0x03B1, 1), (0x1F04, 0x03B1, 1), (0x1F05, 0x03B1, 1), (0x1F06, 0x03B1, 1), (0x1F07, 0x03B1, 1),
    (0x1F08, 0x0391, 0), (0x1F09, 0x0391, 0), (0x1F0A, 0x0391, 1), (0x1F0B, 0x0391, 1), (0x1F0C, 0x0391, 1),
    (0x1F0D, 0x0391, 1), (0x1F0E, 0x0391, 1), (0x1F0F, 0x0391, 1), (0x1F10, 0x03B5, 0), (0x1F11, 0x03B5, 0),
    (0x1F12, 0x03B5, 1), (0x1F13, 0x03B5, 1), (0x1F14, 0x03B5, 1), (0x1F15, 0x03B5, 1), (0x1F18, 0x0395, 0),
    (0x1F19, 0x0395, 0), (0x1F1A, 0x0395, 1), (0x1F1B, 0x0395, 1), (0x1F1C, 0x0395, 1), (0x1F1D, 0x0395, 1),
    (0x1F20, 0x03B7, 0), (0x1F21, 0x03B7, 0), (0x1F22, 0x03B7, 1), (0x1F23, 0x03B7, 1), (0x1F24, 0x03B7, 1),
    (0x1F25, 0x03B7, 1), (0x1F26, 0x03B7, 1), (0x1F27, 0x03B7, 1), (0x1F28, 0x0397, 0), (0x1F29, 0x0397, 0),
    (0x1F2A, 0x0397, 1), (0x1F2B, 0x0397, 1), (0x1F2C, 0x0397, 1), (0x1F2D, 0x0397, 1), (0x1F2E, 0x0397, 1),
    (0x1F2F, 0x0397, 1), (0x1F30, 0x03B9, 0), (0x1F31, 0x03B9, 0), (0x1F32, 0x03B9, 1), (0x1F33, 0x03B9, 1),
    (0x1F34, 0x03B9, 1), (0x1F35, 0x03B9, 1), (0x1F36, 0x03B9, 1), (0x1F37, 0x03B9, 1), (0x1F38, 0x0399, 0),
    (0x1F39, 0x0399, 0), (0x1F3A, 0x0399, 1), (0x1F3B, 0x0399, 1), (0x1F3C, 0x0399, 1), (0x1F3D, 0x0399, 1),
    (0x1F3E, 0x0399, 1), (0x1F3F, 0x0399, 1), (0x1F40, 0x03BF, 0), (0x1F41, 0x03BF, 0), (0x1F42, 0x03BF, 1),
    (0x1F43, 0x03BF, 1), (0x1F44, 0x03BF, 1), (0x1F45, 0x03BF, 1), (0x1F48, 0x039F, 0), (0x1F49, 0x039F, 0),
    (0x1F4A, 0x039F, 1), (0x1F4B, 0x039F, 1), (0x1F4C, 0x039F, 1), (0x1F4D, 0x039F, 1), (0x1F50, 0x03C5, 0),
    (0x1F51, 0x03C5, 0), (0x1F52, 0x03C5, 1), (0x1F53, 0x03C5, 1), (0x1F54, 0x03C5, 1), (0x1F55, 0x03C5, 1),
    (0x1F56, 0x03C5, 1), (0x1F57, 0x03C5, 1), (0x1F59, 0x03A5, 0), (0x1F5B, 0x03A5, 1), (0x1F5D, 0x03A5, 1),
    (0x1F5F, 0x03A5, 1), (0x1F60, 0x03C9, 0), (0x1F61, 0x03C9, 0), (0x1F62, 0x03C9, 1), (0x1F63, 0x03C9, 1),
    (0x1F64, 0x03C9, 1), (0x1F65, 0x03C9, 1), (0x1F66, 0x03C9, 1), (0x1F67, 0x03C9, 1), (0x1F68, 0x03A9, 0),
    (0x1F69, 0x03A9, 0), (0x1F6A, 0x03A9, 1), (0x1F6B, 0x03A9, 1), (0x1F6C, 0x03A9, 1), (0x1F6D, 0x03A9, 1),
    (0x1F6E, 0x03A9, 1), (0x1F6F, 0x03A9, 1), (0x1F70, 0x03B1, 1), (0x1F71, 0x03B1, 1), (0x1F72, 0x03B5, 1),
    (0x1F73, 0x03B5, 1), (0x1F74, 0x03B7, 1), (0x1F75, 0x03B7, 1), (0x1F76, 0x03B9, 1), (0x1F77, 0x03B9, 1),
    (0x1F78, 0x03BF, 1), (0x1F79, 0x03BF, 1), (0x1F7A, 0x03C5, 1), (0x1F7B, 0x03C5, 1), (0x1F7C, 0x03C9, 1),
    (0x1F7D, 0x03C9, 1), (0x1F80, 0x03B1, 4), (0x1F81, 0x03B1, 4), (0x1F82, 0x03B1, 5), (0x1F83, 0x03B1, 5),
    (0x1F84, 0x03B1, 5), (0x1F85, 0x03B1, 5), (0x1F86, 0x03B1, 5), (0x1F87, 0x03B1, 5), (0x1F88, 0x0391, 4),
    (0x1F89, 0x0391, 4), (0x1F8A, 0x0391, 5), (0x1F8B, 0x0391, 5), (0x1F8C, 0x0391, 5), (0x1F8D, 0x0391, 5),
    (0x1F8E, 0x0391, 5), (0x1F8F, 0x0391, 5), (0x1F90, 0x03B7, 4), (0x1F91, 0x03B7, 4), (0x1F92, 0x03B7, 5),
    (0x1F93, 0x03B7, 5), (0x1F94, 0x03B7, 5), (0x1F95, 0x03B7, 5), (0x1F96, 0x03B7, 5), (0x1F97, 0x03B7, 5),
    (0x1F98, 0x0397, 4), (0x1F99, 0x0397, 4), (0x1F9A, 0x0397, 5), (0x1F9B, 0x0397, 5), (0x1F9C, 0x0397, 5),
    (0x1F9D, 0x0397, 5), (0x1F9E, 0x0397, 5), (0x1F9F, 0x0397, 5), (0x1FA0, 0x03C9, 4), (0x1FA1, 0x03C9, 4),
    (0x1FA2, 0x03C9, 5), (0x1FA3, 0x03C9, 5), (0x1FA4, 0x03C9, 5), (0x1FA5, 0x03C9, 5), (0x1FA6, 0x03C9, 5),
    (0x1FA7, 0x03C9, 5), (0x1FA8, 0x03A9, 4), (0x1FA9, 0x03A9, 4), (0x1FAA, 0x03A9, 5), (0x1FAB, 0x03A9, 5),
    (0x1FAC, 0x03A9, 5), (0x1FAD, 0x03A9, 5), (0x1FAE, 0x03A9, 5), (0x1FAF, 0x03A9, 5), (0x1FB0, 0x03B1, 0),
    (0x1FB1, 0x03B1, 0), (0x1FB2, 0x03B1, 5), (0x1FB3, 0x03B1, 4), (0x1FB4, 0x03B1, 5), (0x1FB6, 0x03B1, 1),
    (0x1FB7, 0x03B1, 5), (0x1FB8, 0x0391, 0), (0x1FB9, 0x0391, 0), (0x1FBA, 0x0391, 1), (0x1FBB, 0x0391, 1),
    (0x1FBC, 0x0391, 4), (0x1FBE, 0x03B9, 0), (0x1FC2, 0x03B7, 5), (0x1FC3, 0x03B7, 4), (0x1FC4, 0x03B7, 5),
    (0x1FC6, 0x03B7, 1), (0x1FC7, 0x03B7, 5), (0x1FC8, 0x0395, 1), (0x1FC9, 0x0395, 1), (0x1FCA, 0x0397, 1),
    (0x1FCB, 0x0397, 1), (0x1FCC, 0x0397, 4), (0x1FD0, 0x03B9, 0), (0x1FD1, 0x03B9, 0), (0x1FD2, 0x03B9, 3),
    (0x1FD3, 0x03B9, 3), (0x1FD6, 0x03B9, 1), (0x1FD7, 0x03B9, 3), (0x1FD8, 0x0399, 0), (0x1FD9, 0x0399, 0),
    (0x1FDA, 0x0399, 1), (0x1FDB, 0x0399, 1), (0x1FE0, 0x03C5, 0), (0x1FE1, 0x03C5, 0), (0x1FE2, 0x03C5, 3),
    (0x1FE3, 0x03C5, 3), (0x1FE4, 0x03C1, 0), (0x1FE5, 0x03C1, 0), (0x1FE6, 0x03C5, 1), (0x1FE7, 0x03C5, 3),
    (0x1FE8, 0x03A5, 0), (0x1FE9, 0x03A5, 0), (0x1FEA, 0x03A5, 1), (0x1FEB, 0x03A5, 1), (0x1FEC, 0x03A1, 0),
    (0x1FF2, 0x03C9, 5), (0x1FF3, 0x03C9, 4), (0x1FF4, 0x03C9, 5), (0x1FF6, 0x03C9, 1), (0x1FF7, 0x03C9, 5),
    (0x1FF8, 0x039F, 1), (0x1FF9, 0x039F, 1), (0x1FFA, 0x03A9, 1), (0x1FFB, 0x03A9, 1), (0x1FFC, 0x03A9, 4),
];

/// Full-width forms from the `<wide>` and `<narrow>` decompositions of `UnicodeData.txt` 16.0 (CSS Text 3,
/// §2.1.1), as `(first, last, first full-width form)` runs.
#[rustfmt::skip]
const FULL_WIDTH_RUNS: &[(u32, u32, u32)] = &[
    (0x0020, 0x0020, 0x3000), (0x0021, 0x007E, 0xFF01), (0x00A2, 0x00A3, 0xFFE0), (0x00A5, 0x00A5, 0xFFE5),
    (0x00A6, 0x00A6, 0xFFE4), (0x00AC, 0x00AC, 0xFFE2), (0x00AF, 0x00AF, 0xFFE3), (0x20A9, 0x20A9, 0xFFE6),
    (0x2985, 0x2986, 0xFF5F), (0xFF61, 0xFF61, 0x3002), (0xFF62, 0xFF63, 0x300C), (0xFF64, 0xFF64, 0x3001),
    (0xFF65, 0xFF65, 0x30FB), (0xFF66, 0xFF66, 0x30F2), (0xFF67, 0xFF67, 0x30A1), (0xFF68, 0xFF68, 0x30A3),
    (0xFF69, 0xFF69, 0x30A5), (0xFF6A, 0xFF6A, 0x30A7), (0xFF6B, 0xFF6B, 0x30A9), (0xFF6C, 0xFF6C, 0x30E3),
    (0xFF6D, 0xFF6D, 0x30E5), (0xFF6E, 0xFF6E, 0x30E7), (0xFF6F, 0xFF6F, 0x30C3), (0xFF70, 0xFF70, 0x30FC),
    (0xFF71, 0xFF71, 0x30A2), (0xFF72, 0xFF72, 0x30A4), (0xFF73, 0xFF73, 0x30A6), (0xFF74, 0xFF74, 0x30A8),
    (0xFF75, 0xFF76, 0x30AA), (0xFF77, 0xFF77, 0x30AD), (0xFF78, 0xFF78, 0x30AF), (0xFF79, 0xFF79, 0x30B1),
    (0xFF7A, 0xFF7A, 0x30B3), (0xFF7B, 0xFF7B, 0x30B5), (0xFF7C, 0xFF7C, 0x30B7), (0xFF7D, 0xFF7D, 0x30B9),
    (0xFF7E, 0xFF7E, 0x30BB), (0xFF7F, 0xFF7F, 0x30BD), (0xFF80, 0xFF80, 0x30BF), (0xFF81, 0xFF81, 0x30C1),
    (0xFF82, 0xFF82, 0x30C4), (0xFF83, 0xFF83, 0x30C6), (0xFF84, 0xFF84, 0x30C8), (0xFF85, 0xFF8A, 0x30CA),
    (0xFF8B, 0xFF8B, 0x30D2), (0xFF8C, 0xFF8C, 0x30D5), (0xFF8D, 0xFF8D, 0x30D8), (0xFF8E, 0xFF8E, 0x30DB),
    (0xFF8F, 0xFF93, 0x30DE), (0xFF94, 0xFF94, 0x30E4), (0xFF95, 0xFF95, 0x30E6), (0xFF96, 0xFF9B, 0x30E8),
    (0xFF9C, 0xFF9C, 0x30EF), (0xFF9D, 0xFF9D, 0x30F3), (0xFF9E, 0xFF9F, 0x3099), (0xFFA0, 0xFFA0, 0x3164),
    (0xFFA1, 0xFFBE, 0x3131), (0xFFC2, 0xFFC7, 0x314F), (0xFFCA, 0xFFCF, 0x3155), (0xFFD2, 0xFFD7, 0x315B),
    (0xFFDA, 0xFFDC, 0x3161), (0xFFE8, 0xFFE8, 0x2502), (0xFFE9, 0xFFEC, 0x2190), (0xFFED, 0xFFED, 0x25A0),
    (0xFFEE, 0xFFEE, 0x25CB),
];

/// Small kana and their full-size kana, as `(small kana, full-size kana)` sorted by the small kana; `full-size-kana`
/// maps them as CSS Text 3 and 4, Appendix G defines. Derived from `UnicodeData.txt` 16.0: each Hiragana or Katakana
/// letter named `... SMALL X` maps to the letter of the same name without `SMALL`.
#[rustfmt::skip]
const SMALL_KANA: &[(u32, u32)] = &[
    (0x3041, 0x3042), (0x3043, 0x3044), (0x3045, 0x3046), (0x3047, 0x3048), (0x3049, 0x304A),
    (0x3063, 0x3064), (0x3083, 0x3084), (0x3085, 0x3086), (0x3087, 0x3088), (0x308E, 0x308F),
    (0x3095, 0x304B), (0x3096, 0x3051), (0x30A1, 0x30A2), (0x30A3, 0x30A4), (0x30A5, 0x30A6),
    (0x30A7, 0x30A8), (0x30A9, 0x30AA), (0x30C3, 0x30C4), (0x30E3, 0x30E4), (0x30E5, 0x30E6),
    (0x30E7, 0x30E8), (0x30EE, 0x30EF), (0x30F5, 0x30AB), (0x30F6, 0x30B1), (0x31F0, 0x30AF),
    (0x31F1, 0x30B7), (0x31F2, 0x30B9), (0x31F3, 0x30C8), (0x31F4, 0x30CC), (0x31F5, 0x30CF),
    (0x31F6, 0x30D2), (0x31F7, 0x30D5), (0x31F8, 0x30D8), (0x31F9, 0x30DB), (0x31FA, 0x30E0),
    (0x31FB, 0x30E9), (0x31FC, 0x30EA), (0x31FD, 0x30EB), (0x31FE, 0x30EC), (0x31FF, 0x30ED),
    (0xFF67, 0xFF71), (0xFF68, 0xFF72), (0xFF69, 0xFF73), (0xFF6A, 0xFF74), (0xFF6B, 0xFF75),
    (0xFF6C, 0xFF94), (0xFF6D, 0xFF95), (0xFF6E, 0xFF96), (0xFF6F, 0xFF82), (0x1B132, 0x3053),
    (0x1B150, 0x3090), (0x1B151, 0x3091), (0x1B152, 0x3092), (0x1B155, 0x30B3), (0x1B164, 0x30F0),
    (0x1B165, 0x30F1), (0x1B166, 0x30F2), (0x1B167, 0x30F3),
];

/// Italic forms, as `(first, last, first italic character)` runs; `math-auto` maps a single character to them
/// as MathML Core, §4.2 and C.1 define. Derived from `UnicodeData.txt` 16.0: the `<font>` decompositions of the
/// MATHEMATICAL ITALIC characters, and of U+210E PLANCK CONSTANT for `h`.
#[rustfmt::skip]
const MATH_ITALIC_RUNS: &[(u32, u32, u32)] = &[
    (0x0041, 0x005A, 0x1D434), (0x0061, 0x0067, 0x1D44E), (0x0068, 0x0068, 0x210E), (0x0069, 0x007A, 0x1D456),
    (0x0131, 0x0131, 0x1D6A4), (0x0237, 0x0237, 0x1D6A5), (0x0391, 0x03A1, 0x1D6E2), (0x03A3, 0x03A9, 0x1D6F4),
    (0x03B1, 0x03C9, 0x1D6FC), (0x03D1, 0x03D1, 0x1D717), (0x03D5, 0x03D5, 0x1D719), (0x03D6, 0x03D6, 0x1D71B),
    (0x03F0, 0x03F0, 0x1D718), (0x03F1, 0x03F1, 0x1D71A), (0x03F4, 0x03F4, 0x1D6F3), (0x03F5, 0x03F5, 0x1D716),
    (0x2202, 0x2202, 0x1D715), (0x2207, 0x2207, 0x1D6FB),
];

/// The code points that have an age in `DerivedAge.txt` 16.0 (assigned characters, private use, surrogates,
/// noncharacters), as toggle points: ranges `[first, last + 1)` one after another.
#[rustfmt::skip]
const UNICODE_16_ASSIGNED: &[u32] = &[
    0x0000, 0x0378, 0x037A, 0x0380, 0x0384, 0x038B, 0x038C, 0x038D, 0x038E, 0x03A2,
    0x03A3, 0x0530, 0x0531, 0x0557, 0x0559, 0x058B, 0x058D, 0x0590, 0x0591, 0x05C8,
    0x05D0, 0x05EB, 0x05EF, 0x05F5, 0x0600, 0x070E, 0x070F, 0x074B, 0x074D, 0x07B2,
    0x07C0, 0x07FB, 0x07FD, 0x082E, 0x0830, 0x083F, 0x0840, 0x085C, 0x085E, 0x085F,
    0x0860, 0x086B, 0x0870, 0x088F, 0x0890, 0x0892, 0x0897, 0x0984, 0x0985, 0x098D,
    0x098F, 0x0991, 0x0993, 0x09A9, 0x09AA, 0x09B1, 0x09B2, 0x09B3, 0x09B6, 0x09BA,
    0x09BC, 0x09C5, 0x09C7, 0x09C9, 0x09CB, 0x09CF, 0x09D7, 0x09D8, 0x09DC, 0x09DE,
    0x09DF, 0x09E4, 0x09E6, 0x09FF, 0x0A01, 0x0A04, 0x0A05, 0x0A0B, 0x0A0F, 0x0A11,
    0x0A13, 0x0A29, 0x0A2A, 0x0A31, 0x0A32, 0x0A34, 0x0A35, 0x0A37, 0x0A38, 0x0A3A,
    0x0A3C, 0x0A3D, 0x0A3E, 0x0A43, 0x0A47, 0x0A49, 0x0A4B, 0x0A4E, 0x0A51, 0x0A52,
    0x0A59, 0x0A5D, 0x0A5E, 0x0A5F, 0x0A66, 0x0A77, 0x0A81, 0x0A84, 0x0A85, 0x0A8E,
    0x0A8F, 0x0A92, 0x0A93, 0x0AA9, 0x0AAA, 0x0AB1, 0x0AB2, 0x0AB4, 0x0AB5, 0x0ABA,
    0x0ABC, 0x0AC6, 0x0AC7, 0x0ACA, 0x0ACB, 0x0ACE, 0x0AD0, 0x0AD1, 0x0AE0, 0x0AE4,
    0x0AE6, 0x0AF2, 0x0AF9, 0x0B00, 0x0B01, 0x0B04, 0x0B05, 0x0B0D, 0x0B0F, 0x0B11,
    0x0B13, 0x0B29, 0x0B2A, 0x0B31, 0x0B32, 0x0B34, 0x0B35, 0x0B3A, 0x0B3C, 0x0B45,
    0x0B47, 0x0B49, 0x0B4B, 0x0B4E, 0x0B55, 0x0B58, 0x0B5C, 0x0B5E, 0x0B5F, 0x0B64,
    0x0B66, 0x0B78, 0x0B82, 0x0B84, 0x0B85, 0x0B8B, 0x0B8E, 0x0B91, 0x0B92, 0x0B96,
    0x0B99, 0x0B9B, 0x0B9C, 0x0B9D, 0x0B9E, 0x0BA0, 0x0BA3, 0x0BA5, 0x0BA8, 0x0BAB,
    0x0BAE, 0x0BBA, 0x0BBE, 0x0BC3, 0x0BC6, 0x0BC9, 0x0BCA, 0x0BCE, 0x0BD0, 0x0BD1,
    0x0BD7, 0x0BD8, 0x0BE6, 0x0BFB, 0x0C00, 0x0C0D, 0x0C0E, 0x0C11, 0x0C12, 0x0C29,
    0x0C2A, 0x0C3A, 0x0C3C, 0x0C45, 0x0C46, 0x0C49, 0x0C4A, 0x0C4E, 0x0C55, 0x0C57,
    0x0C58, 0x0C5B, 0x0C5D, 0x0C5E, 0x0C60, 0x0C64, 0x0C66, 0x0C70, 0x0C77, 0x0C8D,
    0x0C8E, 0x0C91, 0x0C92, 0x0CA9, 0x0CAA, 0x0CB4, 0x0CB5, 0x0CBA, 0x0CBC, 0x0CC5,
    0x0CC6, 0x0CC9, 0x0CCA, 0x0CCE, 0x0CD5, 0x0CD7, 0x0CDD, 0x0CDF, 0x0CE0, 0x0CE4,
    0x0CE6, 0x0CF0, 0x0CF1, 0x0CF4, 0x0D00, 0x0D0D, 0x0D0E, 0x0D11, 0x0D12, 0x0D45,
    0x0D46, 0x0D49, 0x0D4A, 0x0D50, 0x0D54, 0x0D64, 0x0D66, 0x0D80, 0x0D81, 0x0D84,
    0x0D85, 0x0D97, 0x0D9A, 0x0DB2, 0x0DB3, 0x0DBC, 0x0DBD, 0x0DBE, 0x0DC0, 0x0DC7,
    0x0DCA, 0x0DCB, 0x0DCF, 0x0DD5, 0x0DD6, 0x0DD7, 0x0DD8, 0x0DE0, 0x0DE6, 0x0DF0,
    0x0DF2, 0x0DF5, 0x0E01, 0x0E3B, 0x0E3F, 0x0E5C, 0x0E81, 0x0E83, 0x0E84, 0x0E85,
    0x0E86, 0x0E8B, 0x0E8C, 0x0EA4, 0x0EA5, 0x0EA6, 0x0EA7, 0x0EBE, 0x0EC0, 0x0EC5,
    0x0EC6, 0x0EC7, 0x0EC8, 0x0ECF, 0x0ED0, 0x0EDA, 0x0EDC, 0x0EE0, 0x0F00, 0x0F48,
    0x0F49, 0x0F6D, 0x0F71, 0x0F98, 0x0F99, 0x0FBD, 0x0FBE, 0x0FCD, 0x0FCE, 0x0FDB,
    0x1000, 0x10C6, 0x10C7, 0x10C8, 0x10CD, 0x10CE, 0x10D0, 0x1249, 0x124A, 0x124E,
    0x1250, 0x1257, 0x1258, 0x1259, 0x125A, 0x125E, 0x1260, 0x1289, 0x128A, 0x128E,
    0x1290, 0x12B1, 0x12B2, 0x12B6, 0x12B8, 0x12BF, 0x12C0, 0x12C1, 0x12C2, 0x12C6,
    0x12C8, 0x12D7, 0x12D8, 0x1311, 0x1312, 0x1316, 0x1318, 0x135B, 0x135D, 0x137D,
    0x1380, 0x139A, 0x13A0, 0x13F6, 0x13F8, 0x13FE, 0x1400, 0x169D, 0x16A0, 0x16F9,
    0x1700, 0x1716, 0x171F, 0x1737, 0x1740, 0x1754, 0x1760, 0x176D, 0x176E, 0x1771,
    0x1772, 0x1774, 0x1780, 0x17DE, 0x17E0, 0x17EA, 0x17F0, 0x17FA, 0x1800, 0x181A,
    0x1820, 0x1879, 0x1880, 0x18AB, 0x18B0, 0x18F6, 0x1900, 0x191F, 0x1920, 0x192C,
    0x1930, 0x193C, 0x1940, 0x1941, 0x1944, 0x196E, 0x1970, 0x1975, 0x1980, 0x19AC,
    0x19B0, 0x19CA, 0x19D0, 0x19DB, 0x19DE, 0x1A1C, 0x1A1E, 0x1A5F, 0x1A60, 0x1A7D,
    0x1A7F, 0x1A8A, 0x1A90, 0x1A9A, 0x1AA0, 0x1AAE, 0x1AB0, 0x1ACF, 0x1B00, 0x1B4D,
    0x1B4E, 0x1BF4, 0x1BFC, 0x1C38, 0x1C3B, 0x1C4A, 0x1C4D, 0x1C8B, 0x1C90, 0x1CBB,
    0x1CBD, 0x1CC8, 0x1CD0, 0x1CFB, 0x1D00, 0x1F16, 0x1F18, 0x1F1E, 0x1F20, 0x1F46,
    0x1F48, 0x1F4E, 0x1F50, 0x1F58, 0x1F59, 0x1F5A, 0x1F5B, 0x1F5C, 0x1F5D, 0x1F5E,
    0x1F5F, 0x1F7E, 0x1F80, 0x1FB5, 0x1FB6, 0x1FC5, 0x1FC6, 0x1FD4, 0x1FD6, 0x1FDC,
    0x1FDD, 0x1FF0, 0x1FF2, 0x1FF5, 0x1FF6, 0x1FFF, 0x2000, 0x2065, 0x2066, 0x2072,
    0x2074, 0x208F, 0x2090, 0x209D, 0x20A0, 0x20C1, 0x20D0, 0x20F1, 0x2100, 0x218C,
    0x2190, 0x242A, 0x2440, 0x244B, 0x2460, 0x2B74, 0x2B76, 0x2B96, 0x2B97, 0x2CF4,
    0x2CF9, 0x2D26, 0x2D27, 0x2D28, 0x2D2D, 0x2D2E, 0x2D30, 0x2D68, 0x2D6F, 0x2D71,
    0x2D7F, 0x2D97, 0x2DA0, 0x2DA7, 0x2DA8, 0x2DAF, 0x2DB0, 0x2DB7, 0x2DB8, 0x2DBF,
    0x2DC0, 0x2DC7, 0x2DC8, 0x2DCF, 0x2DD0, 0x2DD7, 0x2DD8, 0x2DDF, 0x2DE0, 0x2E5E,
    0x2E80, 0x2E9A, 0x2E9B, 0x2EF4, 0x2F00, 0x2FD6, 0x2FF0, 0x3040, 0x3041, 0x3097,
    0x3099, 0x3100, 0x3105, 0x3130, 0x3131, 0x318F, 0x3190, 0x31E6, 0x31EF, 0x321F,
    0x3220, 0xA48D, 0xA490, 0xA4C7, 0xA4D0, 0xA62C, 0xA640, 0xA6F8, 0xA700, 0xA7CE,
    0xA7D0, 0xA7D2, 0xA7D3, 0xA7D4, 0xA7D5, 0xA7DD, 0xA7F2, 0xA82D, 0xA830, 0xA83A,
    0xA840, 0xA878, 0xA880, 0xA8C6, 0xA8CE, 0xA8DA, 0xA8E0, 0xA954, 0xA95F, 0xA97D,
    0xA980, 0xA9CE, 0xA9CF, 0xA9DA, 0xA9DE, 0xA9FF, 0xAA00, 0xAA37, 0xAA40, 0xAA4E,
    0xAA50, 0xAA5A, 0xAA5C, 0xAAC3, 0xAADB, 0xAAF7, 0xAB01, 0xAB07, 0xAB09, 0xAB0F,
    0xAB11, 0xAB17, 0xAB20, 0xAB27, 0xAB28, 0xAB2F, 0xAB30, 0xAB6C, 0xAB70, 0xABEE,
    0xABF0, 0xABFA, 0xAC00, 0xD7A4, 0xD7B0, 0xD7C7, 0xD7CB, 0xD7FC, 0xD800, 0xFA6E,
    0xFA70, 0xFADA, 0xFB00, 0xFB07, 0xFB13, 0xFB18, 0xFB1D, 0xFB37, 0xFB38, 0xFB3D,
    0xFB3E, 0xFB3F, 0xFB40, 0xFB42, 0xFB43, 0xFB45, 0xFB46, 0xFBC3, 0xFBD3, 0xFD90,
    0xFD92, 0xFDC8, 0xFDCF, 0xFE1A, 0xFE20, 0xFE53, 0xFE54, 0xFE67, 0xFE68, 0xFE6C,
    0xFE70, 0xFE75, 0xFE76, 0xFEFD, 0xFEFF, 0xFF00, 0xFF01, 0xFFBF, 0xFFC2, 0xFFC8,
    0xFFCA, 0xFFD0, 0xFFD2, 0xFFD8, 0xFFDA, 0xFFDD, 0xFFE0, 0xFFE7, 0xFFE8, 0xFFEF,
    0xFFF9, 0x1000C, 0x1000D, 0x10027, 0x10028, 0x1003B, 0x1003C, 0x1003E, 0x1003F, 0x1004E,
    0x10050, 0x1005E, 0x10080, 0x100FB, 0x10100, 0x10103, 0x10107, 0x10134, 0x10137, 0x1018F,
    0x10190, 0x1019D, 0x101A0, 0x101A1, 0x101D0, 0x101FE, 0x10280, 0x1029D, 0x102A0, 0x102D1,
    0x102E0, 0x102FC, 0x10300, 0x10324, 0x1032D, 0x1034B, 0x10350, 0x1037B, 0x10380, 0x1039E,
    0x1039F, 0x103C4, 0x103C8, 0x103D6, 0x10400, 0x1049E, 0x104A0, 0x104AA, 0x104B0, 0x104D4,
    0x104D8, 0x104FC, 0x10500, 0x10528, 0x10530, 0x10564, 0x1056F, 0x1057B, 0x1057C, 0x1058B,
    0x1058C, 0x10593, 0x10594, 0x10596, 0x10597, 0x105A2, 0x105A3, 0x105B2, 0x105B3, 0x105BA,
    0x105BB, 0x105BD, 0x105C0, 0x105F4, 0x10600, 0x10737, 0x10740, 0x10756, 0x10760, 0x10768,
    0x10780, 0x10786, 0x10787, 0x107B1, 0x107B2, 0x107BB, 0x10800, 0x10806, 0x10808, 0x10809,
    0x1080A, 0x10836, 0x10837, 0x10839, 0x1083C, 0x1083D, 0x1083F, 0x10856, 0x10857, 0x1089F,
    0x108A7, 0x108B0, 0x108E0, 0x108F3, 0x108F4, 0x108F6, 0x108FB, 0x1091C, 0x1091F, 0x1093A,
    0x1093F, 0x10940, 0x10980, 0x109B8, 0x109BC, 0x109D0, 0x109D2, 0x10A04, 0x10A05, 0x10A07,
    0x10A0C, 0x10A14, 0x10A15, 0x10A18, 0x10A19, 0x10A36, 0x10A38, 0x10A3B, 0x10A3F, 0x10A49,
    0x10A50, 0x10A59, 0x10A60, 0x10AA0, 0x10AC0, 0x10AE7, 0x10AEB, 0x10AF7, 0x10B00, 0x10B36,
    0x10B39, 0x10B56, 0x10B58, 0x10B73, 0x10B78, 0x10B92, 0x10B99, 0x10B9D, 0x10BA9, 0x10BB0,
    0x10C00, 0x10C49, 0x10C80, 0x10CB3, 0x10CC0, 0x10CF3, 0x10CFA, 0x10D28, 0x10D30, 0x10D3A,
    0x10D40, 0x10D66, 0x10D69, 0x10D86, 0x10D8E, 0x10D90, 0x10E60, 0x10E7F, 0x10E80, 0x10EAA,
    0x10EAB, 0x10EAE, 0x10EB0, 0x10EB2, 0x10EC2, 0x10EC5, 0x10EFC, 0x10F28, 0x10F30, 0x10F5A,
    0x10F70, 0x10F8A, 0x10FB0, 0x10FCC, 0x10FE0, 0x10FF7, 0x11000, 0x1104E, 0x11052, 0x11076,
    0x1107F, 0x110C3, 0x110CD, 0x110CE, 0x110D0, 0x110E9, 0x110F0, 0x110FA, 0x11100, 0x11135,
    0x11136, 0x11148, 0x11150, 0x11177, 0x11180, 0x111E0, 0x111E1, 0x111F5, 0x11200, 0x11212,
    0x11213, 0x11242, 0x11280, 0x11287, 0x11288, 0x11289, 0x1128A, 0x1128E, 0x1128F, 0x1129E,
    0x1129F, 0x112AA, 0x112B0, 0x112EB, 0x112F0, 0x112FA, 0x11300, 0x11304, 0x11305, 0x1130D,
    0x1130F, 0x11311, 0x11313, 0x11329, 0x1132A, 0x11331, 0x11332, 0x11334, 0x11335, 0x1133A,
    0x1133B, 0x11345, 0x11347, 0x11349, 0x1134B, 0x1134E, 0x11350, 0x11351, 0x11357, 0x11358,
    0x1135D, 0x11364, 0x11366, 0x1136D, 0x11370, 0x11375, 0x11380, 0x1138A, 0x1138B, 0x1138C,
    0x1138E, 0x1138F, 0x11390, 0x113B6, 0x113B7, 0x113C1, 0x113C2, 0x113C3, 0x113C5, 0x113C6,
    0x113C7, 0x113CB, 0x113CC, 0x113D6, 0x113D7, 0x113D9, 0x113E1, 0x113E3, 0x11400, 0x1145C,
    0x1145D, 0x11462, 0x11480, 0x114C8, 0x114D0, 0x114DA, 0x11580, 0x115B6, 0x115B8, 0x115DE,
    0x11600, 0x11645, 0x11650, 0x1165A, 0x11660, 0x1166D, 0x11680, 0x116BA, 0x116C0, 0x116CA,
    0x116D0, 0x116E4, 0x11700, 0x1171B, 0x1171D, 0x1172C, 0x11730, 0x11747, 0x11800, 0x1183C,
    0x118A0, 0x118F3, 0x118FF, 0x11907, 0x11909, 0x1190A, 0x1190C, 0x11914, 0x11915, 0x11917,
    0x11918, 0x11936, 0x11937, 0x11939, 0x1193B, 0x11947, 0x11950, 0x1195A, 0x119A0, 0x119A8,
    0x119AA, 0x119D8, 0x119DA, 0x119E5, 0x11A00, 0x11A48, 0x11A50, 0x11AA3, 0x11AB0, 0x11AF9,
    0x11B00, 0x11B0A, 0x11BC0, 0x11BE2, 0x11BF0, 0x11BFA, 0x11C00, 0x11C09, 0x11C0A, 0x11C37,
    0x11C38, 0x11C46, 0x11C50, 0x11C6D, 0x11C70, 0x11C90, 0x11C92, 0x11CA8, 0x11CA9, 0x11CB7,
    0x11D00, 0x11D07, 0x11D08, 0x11D0A, 0x11D0B, 0x11D37, 0x11D3A, 0x11D3B, 0x11D3C, 0x11D3E,
    0x11D3F, 0x11D48, 0x11D50, 0x11D5A, 0x11D60, 0x11D66, 0x11D67, 0x11D69, 0x11D6A, 0x11D8F,
    0x11D90, 0x11D92, 0x11D93, 0x11D99, 0x11DA0, 0x11DAA, 0x11EE0, 0x11EF9, 0x11F00, 0x11F11,
    0x11F12, 0x11F3B, 0x11F3E, 0x11F5B, 0x11FB0, 0x11FB1, 0x11FC0, 0x11FF2, 0x11FFF, 0x1239A,
    0x12400, 0x1246F, 0x12470, 0x12475, 0x12480, 0x12544, 0x12F90, 0x12FF3, 0x13000, 0x13456,
    0x13460, 0x143FB, 0x14400, 0x14647, 0x16100, 0x1613A, 0x16800, 0x16A39, 0x16A40, 0x16A5F,
    0x16A60, 0x16A6A, 0x16A6E, 0x16ABF, 0x16AC0, 0x16ACA, 0x16AD0, 0x16AEE, 0x16AF0, 0x16AF6,
    0x16B00, 0x16B46, 0x16B50, 0x16B5A, 0x16B5B, 0x16B62, 0x16B63, 0x16B78, 0x16B7D, 0x16B90,
    0x16D40, 0x16D7A, 0x16E40, 0x16E9B, 0x16F00, 0x16F4B, 0x16F4F, 0x16F88, 0x16F8F, 0x16FA0,
    0x16FE0, 0x16FE5, 0x16FF0, 0x16FF2, 0x17000, 0x187F8, 0x18800, 0x18CD6, 0x18CFF, 0x18D09,
    0x1AFF0, 0x1AFF4, 0x1AFF5, 0x1AFFC, 0x1AFFD, 0x1AFFF, 0x1B000, 0x1B123, 0x1B132, 0x1B133,
    0x1B150, 0x1B153, 0x1B155, 0x1B156, 0x1B164, 0x1B168, 0x1B170, 0x1B2FC, 0x1BC00, 0x1BC6B,
    0x1BC70, 0x1BC7D, 0x1BC80, 0x1BC89, 0x1BC90, 0x1BC9A, 0x1BC9C, 0x1BCA4, 0x1CC00, 0x1CCFA,
    0x1CD00, 0x1CEB4, 0x1CF00, 0x1CF2E, 0x1CF30, 0x1CF47, 0x1CF50, 0x1CFC4, 0x1D000, 0x1D0F6,
    0x1D100, 0x1D127, 0x1D129, 0x1D1EB, 0x1D200, 0x1D246, 0x1D2C0, 0x1D2D4, 0x1D2E0, 0x1D2F4,
    0x1D300, 0x1D357, 0x1D360, 0x1D379, 0x1D400, 0x1D455, 0x1D456, 0x1D49D, 0x1D49E, 0x1D4A0,
    0x1D4A2, 0x1D4A3, 0x1D4A5, 0x1D4A7, 0x1D4A9, 0x1D4AD, 0x1D4AE, 0x1D4BA, 0x1D4BB, 0x1D4BC,
    0x1D4BD, 0x1D4C4, 0x1D4C5, 0x1D506, 0x1D507, 0x1D50B, 0x1D50D, 0x1D515, 0x1D516, 0x1D51D,
    0x1D51E, 0x1D53A, 0x1D53B, 0x1D53F, 0x1D540, 0x1D545, 0x1D546, 0x1D547, 0x1D54A, 0x1D551,
    0x1D552, 0x1D6A6, 0x1D6A8, 0x1D7CC, 0x1D7CE, 0x1DA8C, 0x1DA9B, 0x1DAA0, 0x1DAA1, 0x1DAB0,
    0x1DF00, 0x1DF1F, 0x1DF25, 0x1DF2B, 0x1E000, 0x1E007, 0x1E008, 0x1E019, 0x1E01B, 0x1E022,
    0x1E023, 0x1E025, 0x1E026, 0x1E02B, 0x1E030, 0x1E06E, 0x1E08F, 0x1E090, 0x1E100, 0x1E12D,
    0x1E130, 0x1E13E, 0x1E140, 0x1E14A, 0x1E14E, 0x1E150, 0x1E290, 0x1E2AF, 0x1E2C0, 0x1E2FA,
    0x1E2FF, 0x1E300, 0x1E4D0, 0x1E4FA, 0x1E5D0, 0x1E5FB, 0x1E5FF, 0x1E600, 0x1E7E0, 0x1E7E7,
    0x1E7E8, 0x1E7EC, 0x1E7ED, 0x1E7EF, 0x1E7F0, 0x1E7FF, 0x1E800, 0x1E8C5, 0x1E8C7, 0x1E8D7,
    0x1E900, 0x1E94C, 0x1E950, 0x1E95A, 0x1E95E, 0x1E960, 0x1EC71, 0x1ECB5, 0x1ED01, 0x1ED3E,
    0x1EE00, 0x1EE04, 0x1EE05, 0x1EE20, 0x1EE21, 0x1EE23, 0x1EE24, 0x1EE25, 0x1EE27, 0x1EE28,
    0x1EE29, 0x1EE33, 0x1EE34, 0x1EE38, 0x1EE39, 0x1EE3A, 0x1EE3B, 0x1EE3C, 0x1EE42, 0x1EE43,
    0x1EE47, 0x1EE48, 0x1EE49, 0x1EE4A, 0x1EE4B, 0x1EE4C, 0x1EE4D, 0x1EE50, 0x1EE51, 0x1EE53,
    0x1EE54, 0x1EE55, 0x1EE57, 0x1EE58, 0x1EE59, 0x1EE5A, 0x1EE5B, 0x1EE5C, 0x1EE5D, 0x1EE5E,
    0x1EE5F, 0x1EE60, 0x1EE61, 0x1EE63, 0x1EE64, 0x1EE65, 0x1EE67, 0x1EE6B, 0x1EE6C, 0x1EE73,
    0x1EE74, 0x1EE78, 0x1EE79, 0x1EE7D, 0x1EE7E, 0x1EE7F, 0x1EE80, 0x1EE8A, 0x1EE8B, 0x1EE9C,
    0x1EEA1, 0x1EEA4, 0x1EEA5, 0x1EEAA, 0x1EEAB, 0x1EEBC, 0x1EEF0, 0x1EEF2, 0x1F000, 0x1F02C,
    0x1F030, 0x1F094, 0x1F0A0, 0x1F0AF, 0x1F0B1, 0x1F0C0, 0x1F0C1, 0x1F0D0, 0x1F0D1, 0x1F0F6,
    0x1F100, 0x1F1AE, 0x1F1E6, 0x1F203, 0x1F210, 0x1F23C, 0x1F240, 0x1F249, 0x1F250, 0x1F252,
    0x1F260, 0x1F266, 0x1F300, 0x1F6D8, 0x1F6DC, 0x1F6ED, 0x1F6F0, 0x1F6FD, 0x1F700, 0x1F777,
    0x1F77B, 0x1F7DA, 0x1F7E0, 0x1F7EC, 0x1F7F0, 0x1F7F1, 0x1F800, 0x1F80C, 0x1F810, 0x1F848,
    0x1F850, 0x1F85A, 0x1F860, 0x1F888, 0x1F890, 0x1F8AE, 0x1F8B0, 0x1F8BC, 0x1F8C0, 0x1F8C2,
    0x1F900, 0x1FA54, 0x1FA60, 0x1FA6E, 0x1FA70, 0x1FA7D, 0x1FA80, 0x1FA8A, 0x1FA8F, 0x1FAC7,
    0x1FACE, 0x1FADD, 0x1FADF, 0x1FAEA, 0x1FAF0, 0x1FAF9, 0x1FB00, 0x1FB93, 0x1FB94, 0x1FBFA,
    0x1FFFE, 0x2A6E0, 0x2A700, 0x2B73A, 0x2B740, 0x2B81E, 0x2B820, 0x2CEA2, 0x2CEB0, 0x2EBE1,
    0x2EBF0, 0x2EE5E, 0x2F800, 0x2FA1E, 0x2FFFE, 0x3134B, 0x31350, 0x323B0, 0x3FFFE, 0x40000,
    0x4FFFE, 0x50000, 0x5FFFE, 0x60000, 0x6FFFE, 0x70000, 0x7FFFE, 0x80000, 0x8FFFE, 0x90000,
    0x9FFFE, 0xA0000, 0xAFFFE, 0xB0000, 0xBFFFE, 0xC0000, 0xCFFFE, 0xD0000, 0xDFFFE, 0xE0000,
    0xE0001, 0xE0002, 0xE0020, 0xE0080, 0xE0100, 0xE01F0, 0xEFFFE, 0x110000,
];

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    /// A JSON value, enough of it to read the oracle without a JSON dependency.
    #[derive(Debug)]
    enum Json {
        Null,
        Bool,
        Number,
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn find(&self, key: &str) -> Option<&Json> {
            match self {
                Json::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value),
                other => panic!("{other:?} is not an object"),
            }
        }

        fn get(&self, key: &str) -> &Json {
            self.find(key).unwrap_or_else(|| panic!("no member {key}"))
        }

        fn items(&self) -> &[Json] {
            match self {
                Json::Array(items) => items,
                other => panic!("{other:?} is not an array"),
            }
        }

        fn text(&self) -> Option<&str> {
            match self {
                Json::String(text) => Some(text),
                Json::Null => None,
                other => panic!("{other:?} is not a string or null"),
            }
        }
    }

    fn parse_json(text: &str) -> Json {
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        let value = parse_value(&chars, &mut at);
        skip_space(&chars, &mut at);
        assert_eq!(at, chars.len(), "data after the JSON value");
        value
    }

    fn skip_space(chars: &[char], at: &mut usize) {
        while chars.get(*at).is_some_and(|c| c.is_whitespace()) {
            *at += 1;
        }
    }

    fn expect(chars: &[char], at: &mut usize, literal: &str) {
        for wanted in literal.chars() {
            assert_eq!(chars.get(*at), Some(&wanted), "malformed JSON at {at}");
            *at += 1;
        }
    }

    fn parse_value(chars: &[char], at: &mut usize) -> Json {
        skip_space(chars, at);
        match chars.get(*at) {
            Some('{') => {
                *at += 1;
                let mut members = Vec::new();
                loop {
                    skip_space(chars, at);
                    if chars.get(*at) == Some(&'}') {
                        *at += 1;
                        return Json::Object(members);
                    }
                    let Json::String(key) = parse_value(chars, at) else {
                        panic!("object key at {at} is not a string");
                    };
                    skip_space(chars, at);
                    expect(chars, at, ":");
                    members.push((key, parse_value(chars, at)));
                    skip_space(chars, at);
                    if chars.get(*at) == Some(&',') {
                        *at += 1;
                    }
                }
            }
            Some('[') => {
                *at += 1;
                let mut items = Vec::new();
                loop {
                    skip_space(chars, at);
                    if chars.get(*at) == Some(&']') {
                        *at += 1;
                        return Json::Array(items);
                    }
                    items.push(parse_value(chars, at));
                    skip_space(chars, at);
                    if chars.get(*at) == Some(&',') {
                        *at += 1;
                    }
                }
            }
            Some('"') => {
                *at += 1;
                let mut text = String::new();
                loop {
                    let c = *chars.get(*at).expect("unterminated JSON string");
                    *at += 1;
                    match c {
                        '"' => return Json::String(text),
                        '\\' => {
                            let escaped = *chars.get(*at).expect("unterminated escape");
                            *at += 1;
                            match escaped {
                                '"' | '\\' | '/' => text.push(escaped),
                                'b' => text.push('\u{8}'),
                                'f' => text.push('\u{C}'),
                                'n' => text.push('\n'),
                                'r' => text.push('\r'),
                                't' => text.push('\t'),
                                'u' => {
                                    let mut code = hex_escape(chars, at);
                                    if (0xD800..0xDC00).contains(&code) {
                                        expect(chars, at, "\\u");
                                        let low = hex_escape(chars, at);
                                        assert!(
                                            (0xDC00..0xE000).contains(&low),
                                            "lone surrogate in JSON"
                                        );
                                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                    }
                                    text.push(
                                        char::from_u32(code).expect("lone surrogate in JSON"),
                                    );
                                }
                                other => panic!("invalid JSON escape \\{other}"),
                            }
                        }
                        other => text.push(other),
                    }
                }
            }
            Some('t') => {
                expect(chars, at, "true");
                Json::Bool
            }
            Some('f') => {
                expect(chars, at, "false");
                Json::Bool
            }
            Some('n') => {
                expect(chars, at, "null");
                Json::Null
            }
            _ => {
                let start = *at;
                while chars
                    .get(*at)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
                {
                    *at += 1;
                }
                assert!(*at > start, "malformed JSON at {start}");
                Json::Number
            }
        }
    }

    /// Reads the four hexadecimal digits of a `\u` escape.
    fn hex_escape(chars: &[char], at: &mut usize) -> u32 {
        let digits: String = chars
            .get(*at..*at + 4)
            .expect("short \\u escape")
            .iter()
            .collect();
        *at += 4;
        u32::from_str_radix(&digits, 16).expect("bad \\u escape")
    }

    /// Decodes a list of hexadecimal code points.
    fn code_points<'a>(hex: impl IntoIterator<Item = &'a str>) -> String {
        hex.into_iter()
            .map(|code| {
                let code = u32::from_str_radix(code, 16).expect("hexadecimal code point");
                char::from_u32(code).expect("scalar value")
            })
            .collect()
    }

    fn transform_named(name: &str) -> TextTransform {
        match name {
            "none" => TextTransform::None,
            "uppercase" => TextTransform::Uppercase,
            "lowercase" => TextTransform::Lowercase,
            "capitalize" => TextTransform::Capitalize,
            "full-width" => TextTransform::FullWidth,
            "full-size-kana" => TextTransform::FullSizeKana,
            "math-auto" => TextTransform::MathAuto,
            other => panic!("unknown transform {other}"),
        }
    }

    fn hex(text: &str) -> String {
        text.chars()
            .map(|c| format!("{:04X}", u32::from(c)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Reads a file of `tests/fidelity/fixtures/text-transform-v1` at run time.
    fn read_fixture(name: &str) -> Json {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/text-transform-v1")
            .join(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        parse_json(&text)
    }

    fn fixture() -> Json {
        read_fixture("chromium-linux.json")
    }

    /// Every case of the Chrome 147 oracle `text-transform-v1/chromium-linux.json`: the case transforms in eight
    /// languages, `capitalize` word boundaries, the width and kana texts and `math-auto`.
    #[test]
    fn every_case_of_the_chrome_oracle_matches() {
        let fixture = fixture();
        let results = fixture.get("results").items();
        assert_eq!(results.len(), 707);
        let mut failures = Vec::new();
        for case in results {
            let input = code_points(case.get("input").items().iter().filter_map(Json::text));
            let expected = code_points(case.get("output").items().iter().filter_map(Json::text));
            let transform = case.get("transform").text().expect("transform name");
            let lang = case.get("lang").text();
            let shown = apply_text_transform(&input, transform_named(transform), lang);
            if shown != expected {
                failures.push(format!(
                    "{} {transform} {lang:?}: [{}] gave [{}], Chrome shows [{}]",
                    case.get("text_name").text().unwrap_or(""),
                    hex(&input),
                    hex(&shown),
                    hex(&expected)
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "{} cases differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// The text nodes of a capture's `html`: the text between its tags.
    fn text_nodes(html: &str) -> Vec<&str> {
        let mut nodes = Vec::new();
        for (index, piece) in html.split('<').enumerate() {
            let text = if index == 0 {
                piece
            } else {
                piece.split_once('>').map_or("", |(_, text)| text)
            };
            if !text.is_empty() {
                nodes.push(text);
            }
        }
        nodes
    }

    /// The rendered text of a block whose `white-space` is `normal` (CSS Text 3, §4.1): runs of spaces, tabs and line
    /// feeds become one space, and the spaces at both ends go.
    fn collapse_white_space(text: &str) -> String {
        text.split([' ', '\t', '\n'])
            .filter(|piece| !piece.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Every case of the six follow-up captures `text-transform-v1/chromium-linux-capture-1.json` to `-6.json`
    /// (Chrome 147, the oracle's method; `capture_text_transform_oracle.py --set capture-N`):
    ///
    /// - A case with `html` has several text nodes; the callers transform each node alone (capture 1, part D:
    ///   `x<span>y</span>` under `math-auto`).
    /// - A case with `ws: normal` records the rendered text after white-space collapsing (capture 6, part C). The
    ///   callers transform the text before collapsing it, so the test does the same.
    #[test]
    fn every_case_of_the_capture_fixtures_matches() {
        let sizes = [145, 61, 85, 11, 21, 32];
        let mut failures = Vec::new();
        for (set, size) in (1..).zip(sizes) {
            let fixture = read_fixture(&format!("chromium-linux-capture-{set}.json"));
            let results = fixture.get("results").items();
            assert_eq!(results.len(), size, "capture {set}");
            for case in results {
                let transform = case.get("transform").text().expect("transform name");
                let lang = case.get("lang").text();
                let (input, mut shown) = match case.find("input") {
                    Some(input) => {
                        let input = code_points(input.items().iter().filter_map(Json::text));
                        let shown = apply_text_transform(&input, transform_named(transform), lang);
                        (input, shown)
                    }
                    None => {
                        let html = case.get("html").text().expect("html");
                        let shown = text_nodes(html)
                            .into_iter()
                            .map(|node| {
                                apply_text_transform(node, transform_named(transform), lang)
                            })
                            .collect();
                        (html.to_owned(), shown)
                    }
                };
                if case.find("ws").and_then(Json::text) == Some("normal") {
                    shown = collapse_white_space(&shown);
                }
                let expected =
                    code_points(case.get("output").items().iter().filter_map(Json::text));
                if shown != expected {
                    failures.push(format!(
                        "capture {set} part {} {} {transform} {lang:?}: [{}] gave [{}], Chrome shows [{}]",
                        case.get("part").text().unwrap_or(""),
                        case.find("test").and_then(Json::text).unwrap_or(""),
                        hex(&input),
                        hex(&shown),
                        hex(&expected)
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} cases differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// The test helpers read the fixtures as the tests above need them.
    #[test]
    fn the_test_helpers_read_json_escapes_text_nodes_and_white_space() {
        let Json::String(text) = parse_json(r#""\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00""#) else {
            panic!("not a string");
        };
        assert_eq!(text, "\"\\/\u{8}\u{C}\n\r\t\u{E9}\u{1F600}");
        assert_eq!(text_nodes("x<span>y</span>"), ["x", "y"]);
        assert_eq!(collapse_white_space("\n x \t y \n"), "x y");
    }

    /// After a full stop or colon, `capitalize` passes over exactly the characters UAX #29 rule WB4 ignores: a spacing
    /// mark (Extend) and a zero width joiner as well as the measured combining mark and soft hyphen, but no modifier
    /// letter; the Han iteration marks are words of their own.
    #[test]
    fn capitalize_after_a_split_passes_over_what_wb4_ignores() {
        let capitalize = |text: &str| apply_text_transform(text, TextTransform::Capitalize, None);
        assert_eq!(capitalize("a.\u{903}b"), "A.\u{903}B");
        assert_eq!(capitalize("a.\u{200D}b"), "A.\u{200D}B");
        assert_eq!(capitalize("a:\u{2C6}b"), "A:\u{2C6}b");
        assert_eq!(capitalize("a.\u{303B}b"), "A.\u{303B}B");
        assert_eq!(capitalize("\u{3005}b"), "\u{3005}B");
    }

    /// CSS Text 3, §2.1.1: `<wide>` decompositions map back to the wide character, `<narrow>` ones map forward.
    #[test]
    fn full_width_follows_the_wide_and_narrow_decompositions() {
        let printable: String = (0x21..=0x7E).filter_map(char::from_u32).collect();
        let wide: String = (0xFF01..=0xFF5E).filter_map(char::from_u32).collect();
        assert_eq!(
            apply_text_transform(&printable, TextTransform::FullWidth, None),
            wide
        );
        let cases = [
            (" ", "\u{3000}"),
            (
                "\u{A2}\u{A3}\u{A5}\u{A6}\u{AC}\u{AF}\u{20A9}",
                "\u{FFE0}\u{FFE1}\u{FFE5}\u{FFE4}\u{FFE2}\u{FFE3}\u{FFE6}",
            ),
            ("\u{2985}\u{2986}", "\u{FF5F}\u{FF60}"),
            (
                "\u{FF71}\u{FF76}\u{FF9E}\u{FF9F}",
                "\u{30A2}\u{30AB}\u{3099}\u{309A}",
            ),
            (
                "\u{FF61}\u{FF62}\u{FF63}\u{FF64}\u{FF65}\u{FF70}",
                "\u{3002}\u{300C}\u{300D}\u{3001}\u{30FB}\u{30FC}",
            ),
            (
                "\u{FFA0}\u{FFA1}\u{FFC2}\u{FFDC}",
                "\u{3164}\u{3131}\u{314F}\u{3163}",
            ),
            (
                "\u{FFE8}\u{FFE9}\u{FFEC}\u{FFED}\u{FFEE}",
                "\u{2502}\u{2190}\u{2193}\u{25A0}\u{25CB}",
            ),
            (
                "\u{FF21}\u{3042}\t\u{E9}\u{A0}",
                "\u{FF21}\u{3042}\t\u{E9}\u{A0}",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(
                apply_text_transform(input, TextTransform::FullWidth, Some("ja")),
                expected,
                "{input:?}"
            );
        }
    }

    /// Small kana become their full-size letters, by the names in `UnicodeData.txt` (`... SMALL X` becomes `... X`),
    /// as CSS Text 3 and 4, Appendix G defines; full-size kana and other letters stay as they are.
    /// The full table is checked by `tools/unicode/gen_transform_tables.py --check`.
    /// Chrome 147 does not support `full-size-kana`, so no Chrome capture covers it.
    #[test]
    fn small_kana_become_their_full_size_letters() {
        let cases = [
            ("ぁ", "あ"),
            ("ヶ", "ケ"),
            ("ㇰ", "ク"),
            ("ｧ", "ｱ"),
            ("あ", "あ"),
            ("A", "A"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                apply_text_transform(input, TextTransform::FullSizeKana, None),
                expected
            );
        }
    }

    /// The conditions of `SpecialCasing.txt` look across combining marks whose class is neither 0 nor 230.
    #[test]
    fn special_casing_conditions_skip_marks_of_other_classes() {
        let cases = [
            // Before_Dot and After_I across U+0323 (class 220).
            (
                "I\u{323}\u{307}",
                TextTransform::Lowercase,
                "tr",
                "i\u{323}",
            ),
            // An accent above (class 230) between I and the dot above blocks Before_Dot.
            (
                "I\u{301}\u{307}",
                TextTransform::Lowercase,
                "tr",
                "\u{131}\u{301}\u{307}",
            ),
            // More_Above across U+0328 (class 202).
            (
                "I\u{328}\u{301}",
                TextTransform::Lowercase,
                "lt",
                "i\u{307}\u{328}\u{301}",
            ),
            ("I\u{328}", TextTransform::Lowercase, "lt", "i\u{328}"),
            // After_Soft_Dotted across U+0328, but not across an accent above.
            (
                "i\u{328}\u{307}",
                TextTransform::Uppercase,
                "lt",
                "I\u{328}",
            ),
            (
                "i\u{301}\u{307}",
                TextTransform::Uppercase,
                "lt",
                "I\u{301}\u{307}",
            ),
            ("\u{456}\u{307}", TextTransform::Uppercase, "lt", "\u{406}"),
        ];
        for (input, transform, lang, expected) in cases {
            assert_eq!(
                apply_text_transform(input, transform, Some(lang)),
                expected,
                "{input:?} {lang}"
            );
        }
    }

    /// `Final_Sigma` (The Unicode Standard, §3.13): a cased letter before, none after, case-ignorables passed over.
    #[test]
    fn final_sigma_follows_the_default_case_conversion() {
        let cases = [
            ("\u{3A3}", "\u{3C3}"),
            ("1\u{3A3}", "1\u{3C3}"),
            ("\u{391}\u{3A3}1", "\u{3B1}\u{3C2}1"),
            ("\u{391}\u{3A3}\u{391}", "\u{3B1}\u{3C3}\u{3B1}"),
            ("\u{391}\u{301}\u{3A3}", "\u{3B1}\u{301}\u{3C2}"),
            ("\u{391}\u{3A3}\u{AD}", "\u{3B1}\u{3C2}\u{AD}"),
            ("\u{391}\u{3A3}\u{AD}\u{391}", "\u{3B1}\u{3C3}\u{AD}\u{3B1}"),
            ("\u{391}'\u{3A3}", "\u{3B1}'\u{3C2}"),
            ("A\u{3A3} \u{3A3}", "a\u{3C2} \u{3C3}"),
        ];
        for (input, expected) in cases {
            for lang in [None, Some("el"), Some("tr"), Some("lt")] {
                assert_eq!(
                    apply_text_transform(input, TextTransform::Lowercase, lang),
                    expected,
                    "{input:?}"
                );
            }
        }
    }

    #[test]
    fn language_tags_match_on_their_primary_subtag() {
        assert_eq!(Language::of(None), Language::Default);
        assert_eq!(Language::of(Some("")), Language::Default);
        assert_eq!(Language::of(Some("tr")), Language::Turkic);
        assert_eq!(Language::of(Some("AZ-cyrl")), Language::Turkic);
        assert_eq!(Language::of(Some("tr_TR")), Language::Turkic);
        assert_eq!(Language::of(Some("tur")), Language::Default);
        assert_eq!(Language::of(Some("lt-LT")), Language::Lithuanian);
        assert_eq!(Language::of(Some("El")), Language::Greek);
        assert_eq!(Language::of(Some("grc")), Language::Default);
        assert_eq!(Language::of(Some("-el")), Language::Default);
    }

    /// `capitalize`, `full-width`, `full-size-kana` and `math-auto` map one character to one, which
    /// `text_control.rs` relies on to keep caret offsets.
    #[test]
    fn one_for_one_transforms_keep_the_character_count() {
        let text = "ǆemal ﬁsh ßa ᾀa x.y o'neil ⓐ 𐐨 \u{A7CE}b ｱｧ ぁ \u{301}a ΐ 日本語text";
        for transform in [
            TextTransform::Capitalize,
            TextTransform::FullWidth,
            TextTransform::FullSizeKana,
            TextTransform::MathAuto,
        ] {
            let shown = apply_text_transform(text, transform, None);
            assert_eq!(shown.chars().count(), text.chars().count(), "{transform:?}");
        }
    }

    /// No input the signature allows makes the function panic: unassigned and private-use code points, the last
    /// scalar value, lone marks at either end, and every transform in every language rule.
    #[test]
    fn unusual_input_does_not_panic() {
        let texts = [
            "",
            "\u{307}",
            "\u{345}",
            "I\u{307}",
            "\u{3A3}",
            "\u{3AE}",
            "\u{3B9}\u{344}",
            "\u{10FFFF}\u{E000}\u{FFFF}\u{0}",
            "a\u{301}\u{301}\u{301}.\u{AD}",
            "\u{1F600}\u{1F1EF}\u{1F1F5}\u{200D}",
            "\u{D7FF}\u{E000}\u{1D6A4}",
        ];
        let transforms = [
            TextTransform::None,
            TextTransform::Capitalize,
            TextTransform::Uppercase,
            TextTransform::Lowercase,
            TextTransform::FullWidth,
            TextTransform::FullSizeKana,
            TextTransform::MathAuto,
        ];
        for text in texts {
            for transform in transforms {
                for lang in [None, Some("tr"), Some("lt"), Some("el"), Some("nl")] {
                    let shown = apply_text_transform(text, transform, lang);
                    assert!(
                        text.is_empty() == shown.is_empty(),
                        "{text:?} {transform:?}"
                    );
                }
            }
        }
    }

    /// Long runs of characters the conditions scan across still give the expected result.
    #[test]
    fn long_runs_of_ignorable_characters() {
        let marks = "\u{AD}".repeat(10_000);
        let text = format!("\u{391}\u{3A3}{marks}\u{3A3}{marks}");
        let expected = format!("\u{3B1}\u{3C3}{marks}\u{3C2}{marks}");
        assert_eq!(
            apply_text_transform(&text, TextTransform::Lowercase, None),
            expected
        );
        let etas = format!("\u{3AE} {marks}").repeat(100);
        let shown = apply_text_transform(&etas, TextTransform::Uppercase, Some("el"));
        assert_eq!(shown, format!("\u{389} {marks}").repeat(100));
    }

    /// The generated tables are sorted and their ranges do not overlap, as the binary searches need.
    #[test]
    fn generated_tables_are_sorted_and_disjoint() {
        fn check(name: &str, ranges: impl Iterator<Item = (u32, u32)>) {
            let mut previous: Option<u32> = None;
            for (first, last) in ranges {
                assert!(first <= last, "{name}: {first:X} > {last:X}");
                assert!(
                    previous.is_none_or(|end| end < first),
                    "{name}: {first:X} out of order"
                );
                previous = Some(last);
            }
        }
        check("UPPERCASE_RUNS", UPPERCASE_RUNS.iter().map(|r| (r.0, r.1)));
        check("LOWERCASE_RUNS", LOWERCASE_RUNS.iter().map(|r| (r.0, r.1)));
        check(
            "TITLECASE_EXCEPTIONS",
            TITLECASE_EXCEPTIONS.iter().map(|r| (r.0, r.1)),
        );
        check(
            "SPECIAL_UPPERCASE",
            SPECIAL_UPPERCASE.iter().map(|r| (r.0, r.0)),
        );
        check("CASED", CASED.iter().copied());
        check("CASE_IGNORABLE", CASE_IGNORABLE.iter().copied());
        check("WORD_BREAK_IGNORED", WORD_BREAK_IGNORED.iter().copied());
        check("SOFT_DOTTED", SOFT_DOTTED.iter().copied());
        check(
            "COMBINING_CLASSES",
            COMBINING_CLASSES.iter().map(|r| (r.0, r.1)),
        );
        check("GREEK_LETTERS", GREEK_LETTERS.iter().map(|r| (r.0, r.0)));
        check(
            "FULL_WIDTH_RUNS",
            FULL_WIDTH_RUNS.iter().map(|r| (r.0, r.1)),
        );
        check("SMALL_KANA", SMALL_KANA.iter().map(|r| (r.0, r.0)));
        check(
            "MATH_ITALIC_RUNS",
            MATH_ITALIC_RUNS.iter().map(|r| (r.0, r.1)),
        );
        check("GEORGIAN", GEORGIAN_MKHEDRULI_AND_MTAVRULI.iter().copied());
        assert_eq!(UNICODE_16_ASSIGNED.len() % 2, 0);
        assert!(UNICODE_16_ASSIGNED.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(UPPERCASE_RUNS
            .iter()
            .chain(LOWERCASE_RUNS)
            .all(|r| r.2 >= 1));
    }

    /// Unicode 16.0 data, not the standard library's later version: a few letters per table.
    #[test]
    fn character_data_is_unicode_16() {
        assert!(assigned_in_unicode_16('\u{1C8A}'));
        assert!(assigned_in_unicode_16('\u{10D70}'));
        assert!(!assigned_in_unicode_16('\u{A7CE}'));
        assert!(!assigned_in_unicode_16('\u{16EA0}'));
        assert!(!assigned_in_unicode_16('\u{378}'));
        assert!(!assigned_in_unicode_16('\u{E0080}'));
        // DerivedAge gives private use, surrogate and noncharacter code points an age too.
        assert!(assigned_in_unicode_16('\u{E000}'));
        assert!(assigned_in_unicode_16('\u{10FFFF}'));
        assert_eq!(simple_uppercase('\u{A7CF}'), '\u{A7CF}');
        assert_eq!(simple_uppercase('\u{1C8A}'), '\u{1C89}');
        assert_eq!(simple_lowercase('\u{10D50}'), '\u{10D70}');
        assert_eq!(combining_class('\u{301}'), CombiningClass::Above);
        assert_eq!(combining_class('\u{323}'), CombiningClass::Other);
        assert_eq!(combining_class('a'), CombiningClass::Zero);
    }
}

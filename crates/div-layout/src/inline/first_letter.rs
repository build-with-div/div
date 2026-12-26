//! The text of `::first-letter`: which part of a block's first line the
//! pseudo-element wraps.
//!
//! [`extract_first_letter`] reads the flattened text of an inline formatting
//! context, as `InlineItemsData::apply_first_letter_style` holds it: text
//! nodes after `text-transform`, white-space processing and tab expansion,
//! `\n` for every preserved segment break and `<br>`, and U+FFFC for every
//! atomic inline. It returns the byte range that takes the pseudo style.
//!
//! The text is read one typographic character unit at a time. A unit is an
//! extended grapheme cluster (UAX #29 revision 45, as CSS Pseudo-Elements 4
//! §2.2.1 and CSS Text 3 §1.4 ask) and takes the class of its first code
//! point, so a combining mark stays with whatever it follows.
//!
//! Sources:
//!
//! - CSS Pseudo-Elements 4, §2.2 (`::first-letter`), §2.2.1 (first letters
//!   and associated punctuation) and §2.2.2 (finding the first-letter text);
//! - Unicode 16.0 `UnicodeData.txt` for general categories and UAX #29
//!   revision 45 for grapheme clusters;
//! - the Chrome 147 oracle `tests/fidelity/fixtures/first-letter-v1/
//!   chromium-linux.json`, captured by
//!   `tools/qualification/capture_first_letter_oracle.py`. Where Chrome 147
//!   and the specification differ, the oracle decides; each rule below says
//!   which cases fix it;
//! - "capture 1", `tests/fidelity/fixtures/first-letter-v1/
//!   chromium-linux-capture-1.json`: further Chrome 147 measurements made for
//!   this file with the method of `capture_first_letter_oracle.py` (the
//!   remaining space separators, controls, white space before punctuation,
//!   atomic inlines and `<br>`). The tests read it at run time.

use unicode_segmentation::UnicodeSegmentation;

/// The byte range of the first-letter text in the text given to
/// [`extract_first_letter`].
///
/// Both offsets are on character boundaries and
/// `first_letter_start < first_letter_end`. The caller splits its text items
/// at both offsets and gives the range the `::first-letter` style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstLetterExtraction {
    /// Where the first-letter text starts: the start of the text, because the
    /// leading white space, the preceding punctuation and the letter all
    /// belong to the pseudo-element (see [`extract_first_letter`]).
    pub first_letter_start: usize,
    /// Where the first-letter text ends: after the first letter and the
    /// punctuation that follows it.
    pub first_letter_end: usize,
}

/// Find the first-letter text at the start of `text`.
///
/// `text` is the flattened, white-space-processed text of a block's inline
/// formatting context (see the module documentation). The rules, unit by
/// unit:
///
/// 1. **Leading white space** (see `is_space`) is skipped and stays inside
///    the range. Chrome 147 gives the first-letter box to the spaces before
///    the letter: oracle cases `leading_spaces`, `leading_nbsp`,
///    `leading_ideographic_space`, `leading_tab`, and `leading_newline` with
///    `white-space: normal` (where the caller has already collapsed the run
///    to one space), the `Zs:*:first` sweep, and capture 1
///    part 2 (white space before preceding punctuation, such as `" (abc"`).
/// 2. **Preceding punctuation** (see `UnitClass::Punctuation`) is taken,
///    any number of units (CSS Pseudo-Elements 4 §2.2.1; oracle
///    `two_open`, `quoted_paren`, the `*:after_open_paren` sweep).
/// 3. **White space after preceding punctuation** means there is no
///    first-letter text at all. The specification would take such
///    "intervening typographic space", but Chrome 147 renders no first letter
///    (oracle `open_paren_space`, `open_paren_nbsp`,
///    `open_paren_ideographic_space`, `open_paren_tab`, `spaced_parens`,
///    `period_space_letter`, `space_between_punctuation`,
///    `close_then_letter`, the `Zs:*:after_open_paren` sweep, and
///    capture 1 part 2, `" ( abc"`).
/// 4. **The first letter** is the first unit of any other class: one
///    typographic character unit (CSS Pseudo-Elements 4 §2.2.1). Chrome 147
///    takes any unit that is neither white space nor punctuation, not only
///    L, N and S: see `UnitClass::Letter`.
/// 5. **Following punctuation** is taken, any number of units, and stops at
///    the first unit that is not punctuation, white space included (oracle
///    `letter_close_close_period`, `letter_space_period`,
///    `letter_close_space_period`, `letter_nbsp_close`, the
///    `*:after_letter` sweep).
/// 6. **Stops**: a forced line break (`\n`) or an atomic inline (U+FFFC)
///    before the letter means there is no first-letter text, because the
///    letter must be on the first formatted line and not be preceded by
///    other in-flow content (CSS Pseudo-Elements 4 §2.2.2; oracle
///    `leading_newline` with `white-space: pre`; capture 1 part 3, an image
///    or inline-block before the text and `(<br>abc`). A preserved carriage
///    return acts the same way, a rule taken from Chrome 147's measurement
///    (see `is_stop`). After the letter a stop ends the following
///    punctuation like any other non-punctuation unit (capture 1 part 3,
///    `a<br>.bc`). A stop never joins the first-letter text, even when
///    UAX #29 puts it in the same cluster as what precedes it (a Prepend
///    character before U+FFFC, rule GB9b): the unit is cut before the stop,
///    and the search ends there. This cut is not measured: no Chrome 147
///    case puts a Prepend character before an atomic inline; it follows from
///    the stop rule above.
///
/// Returns `None` when there is no first-letter text: an empty text, only
/// white space or punctuation (oracle `punctuation_only`, `ellipsis_only`,
/// `open_paren_only`, `question_only`), or one of the cases of rules 3 and 6.
///
/// The text is read once, unit by unit, and each class test is a constant
/// time check or a binary search in a fixed table, so the time is linear in
/// the length of the text read.
pub fn extract_first_letter(text: &str) -> Option<FirstLetterExtraction> {
    let mut units = text
        .grapheme_indices(true)
        .map(|(offset, unit)| (offset, cut_before_stop(unit)));
    let mut after_punctuation = false;
    let mut first_letter_end = loop {
        let (offset, (unit, stopped)) = units.next()?;
        match classify(unit) {
            UnitClass::Space if after_punctuation => return None,
            // Unreachable with UAX #29 clusters: only a Prepend character
            // joins a following stop, and no Prepend character is white space
            // or punctuation. Kept so the stop rule holds for any unit.
            UnitClass::Space | UnitClass::Punctuation if stopped => return None,
            UnitClass::Space => {}
            UnitClass::Punctuation => after_punctuation = true,
            UnitClass::Letter if stopped => {
                return Some(FirstLetterExtraction {
                    first_letter_start: 0,
                    first_letter_end: offset + unit.len(),
                })
            }
            UnitClass::Letter => break offset + unit.len(),
            UnitClass::Stop => return None,
        }
    };
    for (offset, (unit, stopped)) in units {
        if classify(unit) != UnitClass::Punctuation {
            break;
        }
        first_letter_end = offset + unit.len();
        // Unreachable with UAX #29 clusters, as above: no Prepend character
        // is punctuation. A cut unit still ends the search.
        if stopped {
            break;
        }
    }
    Some(FirstLetterExtraction {
        first_letter_start: 0,
        first_letter_end,
    })
}

/// Cut a unit before the first stop (see `is_stop`) found after its first
/// code point, and say whether it was cut. The first code point itself is
/// never cut off: a unit that starts with a stop keeps that code point
/// (`"\r\n"` becomes `"\r"`), and `classify` reads it as `UnitClass::Stop`.
fn cut_before_stop(unit: &str) -> (&str, bool) {
    match unit.char_indices().skip(1).find(|&(_, c)| is_stop(c)) {
        Some((index, _)) => (&unit[..index], true),
        None => (unit, false),
    }
}

/// What a typographic character unit is to the first-letter search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnitClass {
    /// White space: skipped before any punctuation, fatal after it, and the
    /// end of following punctuation. See `is_space`. Only a unit that is one
    /// white-space code point counts: white space that carries a combining
    /// mark is a letter (capture 1 part 2, `" \u{301}abc"`).
    Space,
    /// Punctuation: general categories Ps, Pe, Pi, Pf and Po, before or after
    /// the letter.
    ///
    /// CSS Pseudo-Elements 4 §2.2.1 takes all of P* before the letter and P*
    /// except Ps and Pd after it. Chrome 147 instead treats Pc and Pd as
    /// letters in every position (sweep `Pc:*` and `Pd:*`, named
    /// `hyphen_letter`, `em_dash_letter`, `underscore`,
    /// `letter_hyphen_letter`, `letter_em_dash`) and takes Ps after the
    /// letter (sweep `Ps:*:after_letter`).
    Punctuation,
    /// Anything else: the first letter.
    ///
    /// The specification limits the letter to L*, N* and S*. Chrome 147
    /// takes every other unit too: controls, format characters, unassigned
    /// and private-use code points, marks that start a unit, Pc, Pd, U+202F
    /// and U+2029 (the `Cc`, `Cf`, `Cn`, `Co`, `M*:first`, `Pc`, `Pd`,
    /// `Zs:202f` and `Zp` sweeps; named `zwsp_letter`, `soft_hyphen_letter`,
    /// `zwj_letter`, `bom_letter`, `combining_first`, `private_use`;
    /// capture 1 part 1, U+001C and U+001F).
    Letter,
    /// The end of the first line or other in-flow content: see rule 6 of
    /// [`extract_first_letter`].
    Stop,
}

/// The class of a typographic character unit: the class of its first code
/// point, with one exception: a white-space code point followed by marks in
/// the same unit is a letter.
fn classify(unit: &str) -> UnitClass {
    let mut chars = unit.chars();
    // Grapheme iteration never yields an empty unit; an empty one has no
    // first-letter text in it.
    let Some(first) = chars.next() else {
        return UnitClass::Stop;
    };
    if is_stop(first) {
        UnitClass::Stop
    } else if is_space(first) {
        if chars.next().is_none() {
            UnitClass::Space
        } else {
            UnitClass::Letter
        }
    } else if is_punctuation(first) {
        UnitClass::Punctuation
    } else {
        UnitClass::Letter
    }
}

/// Whether `c` ends the first line or is other in-flow content (rule 6 of
/// [`extract_first_letter`]).
///
/// - U+000A LINE FEED: the caller keeps it only for a preserved segment
///   break or a `<br>` (`append_break` in `items_builder.rs`).
/// - U+000D CARRIAGE RETURN: a rule taken from Chrome 147's measurement, which
///   departs from CSS Text 3 §4 (there a carriage return is treated like a
///   space, which would make it leading white space). The caller keeps it
///   only where white space is preserved, and there Chrome 147 draws no first
///   letter for `"\rbc"` (capture 1 part 1, U+000D `first` under `pre`:
///   `sss`). Under `normal` the caller has already turned it into a space.
/// - U+FFFC OBJECT REPLACEMENT CHARACTER: the caller's stand-in for an
///   atomic inline (`append_atomic_inline` in `items_builder.rs`). A U+FFFC
///   written in the document text cannot be told apart from it.
fn is_stop(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{FFFC}')
}

/// White space for the first-letter search.
///
/// - U+0009 CHARACTER TABULATION: CSS Text 3 §4 document white space; oracle
///   `leading_tab` and `open_paren_tab` (the caller expands tabs to spaces in
///   preserving modes, so a tab rarely reaches this function).
/// - U+000B LINE TABULATION and U+000C FORM FEED: capture 1
///   part 1 (both act as white space under `normal` and `pre`). Other
///   controls are letters (U+001C, U+001F there; sweep `Cc`).
/// - The Zs space separators of Unicode 16.0 `UnicodeData.txt` (generated
///   list in `tools/unicode/gen_first_letter_tables.py`), the "typographic space" of CSS
///   Pseudo-Elements 4 §2.2.1, with two oracle corrections: U+3000 counts as
///   white space, although the specification leaves it out (sweep
///   `Zs:3000`, named `leading_ideographic_space`,
///   `open_paren_ideographic_space`), and U+202F NARROW NO-BREAK SPACE does
///   not (sweep `Zs:202f`: it is taken as the letter).
/// - U+2028 LINE SEPARATOR (Zl): oracle sweep `Zl:2028` and named
///   `line_separator`. U+2029 PARAGRAPH SEPARATOR is not white space (sweep
///   `Zp:2029`).
///
/// Every Zs character is measured: U+0020, U+00A0, U+1680, U+2003, U+202F
/// and U+3000 in the fixture, the rest in capture 1 part 1.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\u{B}'
            | '\u{C}'
            | ' '
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2028}'
            | '\u{205F}'
            | '\u{3000}'
    ) || ('\u{2000}'..='\u{200A}').contains(&c)
}

/// Whether `c` is punctuation for the first-letter search: its general
/// category is Ps, Pe, Pi, Pf or Po (see `UnitClass::Punctuation`).
fn is_punctuation(c: char) -> bool {
    PUNCTUATION
        .binary_search_by(|&(low, high)| {
            if high < c {
                std::cmp::Ordering::Less
            } else if low > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Code points whose Unicode 16.0 general category is Ps, Pe, Pi, Pf or Po,
/// as sorted, merged, inclusive ranges.
///
/// Generated by `tools/unicode/gen_first_letter_tables.py` from Unicode 16.0.0
/// `UnicodeData.txt` (sha256 `ff58e582...edb48f`). Pc and Pd are left out
/// on purpose: see `UnitClass::Punctuation`.
const PUNCTUATION: &[(char, char)] = &[
    ('\u{21}', '\u{23}'),
    ('\u{25}', '\u{2a}'),
    ('\u{2c}', '\u{2c}'),
    ('\u{2e}', '\u{2f}'),
    ('\u{3a}', '\u{3b}'),
    ('\u{3f}', '\u{40}'),
    ('\u{5b}', '\u{5d}'),
    ('\u{7b}', '\u{7b}'),
    ('\u{7d}', '\u{7d}'),
    ('\u{a1}', '\u{a1}'),
    ('\u{a7}', '\u{a7}'),
    ('\u{ab}', '\u{ab}'),
    ('\u{b6}', '\u{b7}'),
    ('\u{bb}', '\u{bb}'),
    ('\u{bf}', '\u{bf}'),
    ('\u{37e}', '\u{37e}'),
    ('\u{387}', '\u{387}'),
    ('\u{55a}', '\u{55f}'),
    ('\u{589}', '\u{589}'),
    ('\u{5c0}', '\u{5c0}'),
    ('\u{5c3}', '\u{5c3}'),
    ('\u{5c6}', '\u{5c6}'),
    ('\u{5f3}', '\u{5f4}'),
    ('\u{609}', '\u{60a}'),
    ('\u{60c}', '\u{60d}'),
    ('\u{61b}', '\u{61b}'),
    ('\u{61d}', '\u{61f}'),
    ('\u{66a}', '\u{66d}'),
    ('\u{6d4}', '\u{6d4}'),
    ('\u{700}', '\u{70d}'),
    ('\u{7f7}', '\u{7f9}'),
    ('\u{830}', '\u{83e}'),
    ('\u{85e}', '\u{85e}'),
    ('\u{964}', '\u{965}'),
    ('\u{970}', '\u{970}'),
    ('\u{9fd}', '\u{9fd}'),
    ('\u{a76}', '\u{a76}'),
    ('\u{af0}', '\u{af0}'),
    ('\u{c77}', '\u{c77}'),
    ('\u{c84}', '\u{c84}'),
    ('\u{df4}', '\u{df4}'),
    ('\u{e4f}', '\u{e4f}'),
    ('\u{e5a}', '\u{e5b}'),
    ('\u{f04}', '\u{f12}'),
    ('\u{f14}', '\u{f14}'),
    ('\u{f3a}', '\u{f3d}'),
    ('\u{f85}', '\u{f85}'),
    ('\u{fd0}', '\u{fd4}'),
    ('\u{fd9}', '\u{fda}'),
    ('\u{104a}', '\u{104f}'),
    ('\u{10fb}', '\u{10fb}'),
    ('\u{1360}', '\u{1368}'),
    ('\u{166e}', '\u{166e}'),
    ('\u{169b}', '\u{169c}'),
    ('\u{16eb}', '\u{16ed}'),
    ('\u{1735}', '\u{1736}'),
    ('\u{17d4}', '\u{17d6}'),
    ('\u{17d8}', '\u{17da}'),
    ('\u{1800}', '\u{1805}'),
    ('\u{1807}', '\u{180a}'),
    ('\u{1944}', '\u{1945}'),
    ('\u{1a1e}', '\u{1a1f}'),
    ('\u{1aa0}', '\u{1aa6}'),
    ('\u{1aa8}', '\u{1aad}'),
    ('\u{1b4e}', '\u{1b4f}'),
    ('\u{1b5a}', '\u{1b60}'),
    ('\u{1b7d}', '\u{1b7f}'),
    ('\u{1bfc}', '\u{1bff}'),
    ('\u{1c3b}', '\u{1c3f}'),
    ('\u{1c7e}', '\u{1c7f}'),
    ('\u{1cc0}', '\u{1cc7}'),
    ('\u{1cd3}', '\u{1cd3}'),
    ('\u{2016}', '\u{2027}'),
    ('\u{2030}', '\u{203e}'),
    ('\u{2041}', '\u{2043}'),
    ('\u{2045}', '\u{2051}'),
    ('\u{2053}', '\u{2053}'),
    ('\u{2055}', '\u{205e}'),
    ('\u{207d}', '\u{207e}'),
    ('\u{208d}', '\u{208e}'),
    ('\u{2308}', '\u{230b}'),
    ('\u{2329}', '\u{232a}'),
    ('\u{2768}', '\u{2775}'),
    ('\u{27c5}', '\u{27c6}'),
    ('\u{27e6}', '\u{27ef}'),
    ('\u{2983}', '\u{2998}'),
    ('\u{29d8}', '\u{29db}'),
    ('\u{29fc}', '\u{29fd}'),
    ('\u{2cf9}', '\u{2cfc}'),
    ('\u{2cfe}', '\u{2cff}'),
    ('\u{2d70}', '\u{2d70}'),
    ('\u{2e00}', '\u{2e16}'),
    ('\u{2e18}', '\u{2e19}'),
    ('\u{2e1b}', '\u{2e2e}'),
    ('\u{2e30}', '\u{2e39}'),
    ('\u{2e3c}', '\u{2e3f}'),
    ('\u{2e41}', '\u{2e4f}'),
    ('\u{2e52}', '\u{2e5c}'),
    ('\u{3001}', '\u{3003}'),
    ('\u{3008}', '\u{3011}'),
    ('\u{3014}', '\u{301b}'),
    ('\u{301d}', '\u{301f}'),
    ('\u{303d}', '\u{303d}'),
    ('\u{30fb}', '\u{30fb}'),
    ('\u{a4fe}', '\u{a4ff}'),
    ('\u{a60d}', '\u{a60f}'),
    ('\u{a673}', '\u{a673}'),
    ('\u{a67e}', '\u{a67e}'),
    ('\u{a6f2}', '\u{a6f7}'),
    ('\u{a874}', '\u{a877}'),
    ('\u{a8ce}', '\u{a8cf}'),
    ('\u{a8f8}', '\u{a8fa}'),
    ('\u{a8fc}', '\u{a8fc}'),
    ('\u{a92e}', '\u{a92f}'),
    ('\u{a95f}', '\u{a95f}'),
    ('\u{a9c1}', '\u{a9cd}'),
    ('\u{a9de}', '\u{a9df}'),
    ('\u{aa5c}', '\u{aa5f}'),
    ('\u{aade}', '\u{aadf}'),
    ('\u{aaf0}', '\u{aaf1}'),
    ('\u{abeb}', '\u{abeb}'),
    ('\u{fd3e}', '\u{fd3f}'),
    ('\u{fe10}', '\u{fe19}'),
    ('\u{fe30}', '\u{fe30}'),
    ('\u{fe35}', '\u{fe4c}'),
    ('\u{fe50}', '\u{fe52}'),
    ('\u{fe54}', '\u{fe57}'),
    ('\u{fe59}', '\u{fe61}'),
    ('\u{fe68}', '\u{fe68}'),
    ('\u{fe6a}', '\u{fe6b}'),
    ('\u{ff01}', '\u{ff03}'),
    ('\u{ff05}', '\u{ff0a}'),
    ('\u{ff0c}', '\u{ff0c}'),
    ('\u{ff0e}', '\u{ff0f}'),
    ('\u{ff1a}', '\u{ff1b}'),
    ('\u{ff1f}', '\u{ff20}'),
    ('\u{ff3b}', '\u{ff3d}'),
    ('\u{ff5b}', '\u{ff5b}'),
    ('\u{ff5d}', '\u{ff5d}'),
    ('\u{ff5f}', '\u{ff65}'),
    ('\u{10100}', '\u{10102}'),
    ('\u{1039f}', '\u{1039f}'),
    ('\u{103d0}', '\u{103d0}'),
    ('\u{1056f}', '\u{1056f}'),
    ('\u{10857}', '\u{10857}'),
    ('\u{1091f}', '\u{1091f}'),
    ('\u{1093f}', '\u{1093f}'),
    ('\u{10a50}', '\u{10a58}'),
    ('\u{10a7f}', '\u{10a7f}'),
    ('\u{10af0}', '\u{10af6}'),
    ('\u{10b39}', '\u{10b3f}'),
    ('\u{10b99}', '\u{10b9c}'),
    ('\u{10f55}', '\u{10f59}'),
    ('\u{10f86}', '\u{10f89}'),
    ('\u{11047}', '\u{1104d}'),
    ('\u{110bb}', '\u{110bc}'),
    ('\u{110be}', '\u{110c1}'),
    ('\u{11140}', '\u{11143}'),
    ('\u{11174}', '\u{11175}'),
    ('\u{111c5}', '\u{111c8}'),
    ('\u{111cd}', '\u{111cd}'),
    ('\u{111db}', '\u{111db}'),
    ('\u{111dd}', '\u{111df}'),
    ('\u{11238}', '\u{1123d}'),
    ('\u{112a9}', '\u{112a9}'),
    ('\u{113d4}', '\u{113d5}'),
    ('\u{113d7}', '\u{113d8}'),
    ('\u{1144b}', '\u{1144f}'),
    ('\u{1145a}', '\u{1145b}'),
    ('\u{1145d}', '\u{1145d}'),
    ('\u{114c6}', '\u{114c6}'),
    ('\u{115c1}', '\u{115d7}'),
    ('\u{11641}', '\u{11643}'),
    ('\u{11660}', '\u{1166c}'),
    ('\u{116b9}', '\u{116b9}'),
    ('\u{1173c}', '\u{1173e}'),
    ('\u{1183b}', '\u{1183b}'),
    ('\u{11944}', '\u{11946}'),
    ('\u{119e2}', '\u{119e2}'),
    ('\u{11a3f}', '\u{11a46}'),
    ('\u{11a9a}', '\u{11a9c}'),
    ('\u{11a9e}', '\u{11aa2}'),
    ('\u{11b00}', '\u{11b09}'),
    ('\u{11be1}', '\u{11be1}'),
    ('\u{11c41}', '\u{11c45}'),
    ('\u{11c70}', '\u{11c71}'),
    ('\u{11ef7}', '\u{11ef8}'),
    ('\u{11f43}', '\u{11f4f}'),
    ('\u{11fff}', '\u{11fff}'),
    ('\u{12470}', '\u{12474}'),
    ('\u{12ff1}', '\u{12ff2}'),
    ('\u{16a6e}', '\u{16a6f}'),
    ('\u{16af5}', '\u{16af5}'),
    ('\u{16b37}', '\u{16b3b}'),
    ('\u{16b44}', '\u{16b44}'),
    ('\u{16d6d}', '\u{16d6f}'),
    ('\u{16e97}', '\u{16e9a}'),
    ('\u{16fe2}', '\u{16fe2}'),
    ('\u{1bc9f}', '\u{1bc9f}'),
    ('\u{1da87}', '\u{1da8b}'),
    ('\u{1e5ff}', '\u{1e5ff}'),
    ('\u{1e95e}', '\u{1e95f}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The Chrome 147 oracle, relative to this crate.
    const ORACLE: &str = "../../tests/fidelity/fixtures/first-letter-v1/chromium-linux.json";

    fn range(text: &str) -> Option<(usize, usize)> {
        extract_first_letter(text).map(|r| (r.first_letter_start, r.first_letter_end))
    }

    fn first_letter_text(text: &str) -> Option<&str> {
        extract_first_letter(text).map(|r| &text[r.first_letter_start..r.first_letter_end])
    }

    /// One code point of the text the caller passes, with the oracle marks of
    /// the code points of the captured text it stands for.
    struct Processed {
        ch: char,
        marks: Vec<char>,
    }

    /// The text `InlineItemsBuilder::append_text` makes of one text node
    /// without `text-transform`: under `white-space: normal` every run of
    /// space, tab, line feed, carriage return and form feed becomes one
    /// space (`collapse_whitespace`); under `pre` the text is kept and a tab
    /// becomes spaces (`expand_tabs`; how many does not matter here).
    fn process(input: &[char], marks: &[char], white_space: &str) -> Vec<Processed> {
        let mut out: Vec<Processed> = Vec::new();
        let mut in_run = false;
        for (&ch, &mark) in input.iter().zip(marks) {
            match white_space {
                "normal" => {
                    if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{C}') {
                        match out.last_mut() {
                            Some(last) if in_run => last.marks.push(mark),
                            _ => out.push(Processed {
                                ch: ' ',
                                marks: vec![mark],
                            }),
                        }
                        in_run = true;
                    } else {
                        out.push(Processed {
                            ch,
                            marks: vec![mark],
                        });
                        in_run = false;
                    }
                }
                "pre" if ch == '\t' => {
                    for _ in 0..4 {
                        out.push(Processed {
                            ch: ' ',
                            marks: vec![mark],
                        });
                    }
                }
                "pre" => out.push(Processed {
                    ch,
                    marks: vec![mark],
                }),
                other => panic!("the oracle has an unknown white-space value {other}"),
            }
        }
        out
    }

    /// The expected result for a processed text: the byte range of the code
    /// points Chrome drew in the first letter (`L`), or `None` when it drew
    /// none. Every code point of a collapsed run must carry the same mark,
    /// and the `L` code points must be contiguous.
    fn expected(processed: &[Processed]) -> Result<Option<(usize, usize)>, String> {
        let mut start = None;
        let mut end = None;
        let mut offset = 0;
        for unit in processed {
            let first = unit.marks[0];
            if unit.marks.iter().any(|&m| m != first) {
                return Err(format!("a collapsed run has marks {:?}", unit.marks));
            }
            let next = offset + unit.ch.len_utf8();
            match first {
                'L' => {
                    if end.is_some_and(|e| e != offset) {
                        return Err("the first-letter code points are not contiguous".into());
                    }
                    start.get_or_insert(offset);
                    end = Some(next);
                }
                's' | '-' => {}
                other => return Err(format!("unknown mark {other}")),
            }
            offset = next;
        }
        Ok(start.zip(end))
    }

    /// Read a fixture, given relative to this crate, at run time.
    fn fixture(relative: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        serde_json::from_str(&json).expect("the fixture is JSON")
    }

    fn label(case: &serde_json::Value) -> String {
        let field = |key: &str| case[key].as_str().unwrap_or("").to_string();
        if field("kind") == "sweep" {
            format!(
                "sweep {}:{}:{}",
                field("category"),
                field("sample"),
                field("pattern")
            )
        } else {
            format!("{} ({})", field("name"), field("white_space"))
        }
    }

    /// Code points written in hexadecimal, as the fixtures record them.
    fn hex_chars(code_points: &serde_json::Value) -> Vec<char> {
        code_points
            .as_array()
            .expect("code points are an array")
            .iter()
            .map(|hex| {
                let hex = hex.as_str().expect("a code point is a string");
                let value = u32::from_str_radix(hex, 16).expect("a code point is hexadecimal");
                char::from_u32(value).expect("a code point is a scalar value")
            })
            .collect()
    }

    /// Every case of the Chrome 147 oracle: the sweep of general categories
    /// in three positions and the named cases under `normal` and `pre`.
    #[test]
    fn chrome_147_oracle_cases() {
        let oracle = fixture(ORACLE);
        assert_eq!(oracle["chromium"], "147.0.7727.50");
        let results = oracle["results"].as_array().expect("results is an array");
        assert_eq!(results.len(), 558);
        let mut failures = Vec::new();
        for case in results {
            let input = hex_chars(&case["input"]);
            let marks: Vec<char> = case["marks"]
                .as_str()
                .expect("marks is a string")
                .chars()
                .collect();
            let white_space = case["white_space"].as_str().expect("white_space");
            failures.extend(check_measured(&label(case), &input, &marks, white_space));
        }
        assert!(
            failures.is_empty(),
            "{} oracle cases differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// Capture 1, relative to this crate: Chrome 147 measurements made for
    /// this file (pinned Chrome 147.0.7727.50, measured with the method of
    /// `capture_first_letter_oracle.py`).
    const CAPTURE_1: &str =
        "../../tests/fidelity/fixtures/first-letter-v1/chromium-linux-capture-1.json";

    /// Check one measured text node with the oracle harness: the failure, if
    /// any.
    fn check_measured(
        label: &str,
        input: &[char],
        marks: &[char],
        white_space: &str,
    ) -> Option<String> {
        assert_eq!(input.len(), marks.len(), "{label}");
        check_processed(label, &process(input, marks, white_space))
    }

    /// Check the function against processed text and its marks: the
    /// failure, if any.
    fn check_processed(label: &str, processed: &[Processed]) -> Option<String> {
        let text: String = processed.iter().map(|p| p.ch).collect();
        let want = match expected(processed) {
            Ok(want) => want,
            Err(why) => return Some(format!("{label}: {why}")),
        };
        let got = range(&text);
        (got != want).then(|| format!("{label}: text {text:?}, want {want:?}, got {got:?}"))
    }

    /// One piece of a capture 1 markup case as the caller flattens it.
    enum Piece {
        /// The text node with this index in the case's `nodes`.
        Text(usize),
        /// An atomic inline, which the caller writes as U+FFFC
        /// (`append_atomic_inline`). It takes the mark of the text node it
        /// holds, by index, or `s` for an image, which holds none.
        Atomic(Option<usize>),
        /// A `<br>`, which the caller writes as a line feed
        /// (`append_break`). Chrome gives it no first-letter box.
        Break,
    }

    /// The flattened form of every markup case of capture 1 part 3, by its
    /// `html`.
    const MARKUP: &[(&str, &[Piece])] = &[
        (
            "<img style=\"display:inline-block;width:10px;height:10px\">abc",
            &[Piece::Atomic(None), Piece::Text(0)],
        ),
        (
            "<span style=\"display:inline-block\">x</span>abc",
            &[Piece::Atomic(Some(0)), Piece::Text(1)],
        ),
        (
            "(<span style=\"display:inline-block\">x</span>abc",
            &[Piece::Text(0), Piece::Atomic(Some(1)), Piece::Text(2)],
        ),
        ("a<br>.bc", &[Piece::Text(0), Piece::Break, Piece::Text(1)]),
        ("(<br>abc", &[Piece::Text(0), Piece::Break, Piece::Text(1)]),
        ("<span>(</span> abc", &[Piece::Text(0), Piece::Text(1)]),
    ];

    /// The code points and marks of one recorded text node.
    fn node(case: &serde_json::Value, index: usize) -> (Vec<char>, Vec<char>) {
        let node = &case["nodes"][index];
        let marks = node["marks"].as_str().expect("marks is a string");
        (hex_chars(&node["text"]), marks.chars().collect())
    }

    /// Every case of capture 1: part 1 (the remaining space separators and
    /// controls in three positions), part 2 (white space before preceding
    /// punctuation) and part 3 (atomic inlines and `<br>`, in the caller's
    /// flattened form).
    #[test]
    fn capture_1_cases() {
        let capture = fixture(CAPTURE_1);
        assert_eq!(capture["chromium"], "147.0.7727.50");
        let results = capture["results"].as_array().expect("results is an array");
        assert_eq!(results.len(), 118);
        let (mut texts, mut markups) = (0, 0);
        let mut failures = Vec::new();
        for case in results {
            let white_space = case["white_space"].as_str().expect("white_space");
            let nodes = case["nodes"].as_array().expect("nodes is an array");
            match case["kind"].as_str() {
                Some(kind @ ("sweep" | "text")) => {
                    assert_eq!(nodes.len(), 1);
                    let (input, marks) = node(case, 0);
                    assert_eq!(input, hex_chars(&case["input"]));
                    let label = format!("capture 1 {kind} {input:?} ({white_space})");
                    failures.extend(check_measured(&label, &input, &marks, white_space));
                    texts += 1;
                }
                Some("markup") => {
                    let html = case["html"].as_str().expect("html is a string");
                    let pieces = MARKUP
                        .iter()
                        .find(|(known, _)| *known == html)
                        .map(|(_, pieces)| *pieces)
                        .unwrap_or_else(|| panic!("no flattened form for {html}"));
                    let recorded = pieces
                        .iter()
                        .filter(|piece| matches!(piece, Piece::Text(_) | Piece::Atomic(Some(_))))
                        .count();
                    assert_eq!(recorded, nodes.len(), "{html}");
                    let mut processed = Vec::new();
                    for piece in pieces {
                        match *piece {
                            Piece::Text(index) => {
                                let (input, marks) = node(case, index);
                                assert_eq!(input.len(), marks.len(), "{html}");
                                processed.extend(process(&input, &marks, white_space));
                            }
                            Piece::Atomic(held) => {
                                let mark = held.map_or('s', |index| node(case, index).1[0]);
                                processed.push(Processed {
                                    ch: '\u{FFFC}',
                                    marks: vec![mark],
                                });
                            }
                            Piece::Break => processed.push(Processed {
                                ch: '\n',
                                marks: vec!['s'],
                            }),
                        }
                    }
                    let label = format!("capture 1 {html} ({white_space})");
                    failures.extend(check_processed(&label, &processed));
                    markups += 1;
                }
                other => panic!("capture 1 has an unknown kind {other:?}"),
            }
        }
        assert_eq!((texts, markups), (106, 12));
        assert!(
            failures.is_empty(),
            "{} capture 1 cases differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// The punctuation table agrees with the Unicode 16.0 general category
    /// the oracle records for every sweep sample.
    #[test]
    fn punctuation_table_matches_oracle_categories() {
        let oracle = fixture(ORACLE);
        assert_eq!(oracle["unicode_version"]["u16_letter_is_letter"], true);
        assert_eq!(oracle["unicode_version"]["u17_letter_is_letter"], false);
        let mut seen = 0;
        for case in oracle["results"].as_array().expect("results") {
            if case["kind"] != "sweep" || case["pattern"] != "first" {
                continue;
            }
            let category = case["category"].as_str().expect("category");
            let sample = u32::from_str_radix(case["sample"].as_str().expect("sample"), 16)
                .expect("hexadecimal sample");
            let c = char::from_u32(sample).expect("scalar value");
            let want = matches!(category, "Ps" | "Pe" | "Pi" | "Pf" | "Po");
            assert_eq!(is_punctuation(c), want, "U+{sample:04X} is {category}");
            seen += 1;
        }
        assert_eq!(seen, 128);
    }

    #[test]
    fn punctuation_table_is_sorted_and_disjoint() {
        for pair in PUNCTUATION.windows(2) {
            assert!(pair[0].0 <= pair[0].1, "{pair:?}");
            assert!((pair[0].1 as u32) + 1 < pair[1].0 as u32, "{pair:?}");
        }
        let (low, high) = PUNCTUATION[PUNCTUATION.len() - 1];
        assert!(low <= high);
    }

    #[test]
    fn punctuation_table_edges() {
        // UnicodeData.txt 16.0: '!' Po, '$' Sc, '(' Ps, ')' Pe, '-' Pd,
        // '_' Pc, U+00AB Pi, U+00BB Pf, U+2010 Pd, U+2016 Po, U+2027 Po,
        // U+2028 Zl, U+1E95F Po, U+1E960 unassigned.
        for c in [
            '!',
            '(',
            ')',
            '\u{AB}',
            '\u{BB}',
            '\u{2016}',
            '\u{2027}',
            '\u{1E95F}',
        ] {
            assert!(is_punctuation(c), "U+{:04X}", c as u32);
        }
        for c in [
            '$',
            '-',
            '_',
            'a',
            '\u{2010}',
            '\u{2028}',
            '\u{1E960}',
            '\u{10FFFF}',
        ] {
            assert!(!is_punctuation(c), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn first_letter_of_plain_text() {
        assert_eq!(first_letter_text("Hello world"), Some("H"));
        assert_eq!(range("abc"), Some((0, 1)));
    }

    #[test]
    fn multibyte_letters_end_on_character_boundaries() {
        assert_eq!(first_letter_text("Über alles"), Some("Ü"));
        assert_eq!(first_letter_text("漢字テスト"), Some("漢"));
        assert_eq!(first_letter_text("\u{10400}bc"), Some("\u{10400}"));
    }

    #[test]
    fn letter_is_a_grapheme_cluster() {
        assert_eq!(first_letter_text("e\u{301}xy"), Some("e\u{301}"));
        assert_eq!(
            first_letter_text("\u{1F1EF}\u{1F1F5}abc"),
            Some("\u{1F1EF}\u{1F1F5}")
        );
        assert_eq!(
            first_letter_text("\u{915}\u{94D}\u{937}\u{93F} abc"),
            Some("\u{915}\u{94D}\u{937}\u{93F}")
        );
        assert_eq!(
            first_letter_text("\u{1100}\u{1161}\u{11A8} abc"),
            Some("\u{1100}\u{1161}\u{11A8}")
        );
        // A prepended format character joins the following letter.
        assert_eq!(first_letter_text("\u{600}bc"), Some("\u{600}b"));
    }

    #[test]
    fn punctuation_around_the_letter() {
        assert_eq!(first_letter_text("\"Hello"), Some("\"H"));
        assert_eq!(first_letter_text("A.bc"), Some("A."));
        assert_eq!(first_letter_text("(A)rest"), Some("(A)"));
        assert_eq!(first_letter_text("\"(a)\" bc"), Some("\"(a)\""));
        assert_eq!(first_letter_text("a(c"), Some("a("));
        assert_eq!(first_letter_text("\u{BF}abc?"), Some("\u{BF}a"));
    }

    #[test]
    fn a_mark_after_punctuation_stays_with_the_punctuation() {
        assert_eq!(first_letter_text("(\u{301}b"), Some("(\u{301}b"));
        assert_eq!(first_letter_text("(\u{200D}b"), Some("(\u{200D}b"));
    }

    #[test]
    fn dashes_and_connectors_are_letters() {
        assert_eq!(first_letter_text("-abc"), Some("-"));
        assert_eq!(first_letter_text("_abc"), Some("_"));
        assert_eq!(first_letter_text("a-bc"), Some("a"));
        assert_eq!(first_letter_text("a\u{2014} bc"), Some("a"));
        assert_eq!(first_letter_text("(-b"), Some("(-"));
    }

    #[test]
    fn other_characters_are_letters() {
        assert_eq!(first_letter_text("$5 abc"), Some("$"));
        assert_eq!(first_letter_text("1st place"), Some("1"));
        assert_eq!(first_letter_text("\u{200B}abc"), Some("\u{200B}"));
        assert_eq!(first_letter_text("\u{1}bc"), Some("\u{1}"));
        assert_eq!(first_letter_text("\u{202F}bc"), Some("\u{202F}"));
        assert_eq!(first_letter_text("\u{2029}bc"), Some("\u{2029}"));
        assert_eq!(first_letter_text("\u{301}abc"), Some("\u{301}"));
        assert_eq!(first_letter_text("\u{1F}bc"), Some("\u{1F}"));
        // White space carrying a combining mark is a letter.
        assert_eq!(first_letter_text(" \u{301}abc"), Some(" \u{301}"));
    }

    #[test]
    fn leading_white_space_belongs_to_the_first_letter() {
        assert_eq!(range(" abc"), Some((0, 2)));
        assert_eq!(range("   abc"), Some((0, 4)));
        assert_eq!(first_letter_text("\u{A0}abc"), Some("\u{A0}a"));
        assert_eq!(first_letter_text("\u{3000}abc"), Some("\u{3000}a"));
        assert_eq!(first_letter_text("\u{2028}abc"), Some("\u{2028}a"));
        assert_eq!(first_letter_text("\tabc"), Some("\ta"));
        assert_eq!(first_letter_text(" (abc"), Some(" (a"));
        assert_eq!(first_letter_text("\u{B}bc"), Some("\u{B}b"));
        assert_eq!(first_letter_text("\u{C}bc"), Some("\u{C}b"));
        assert_eq!(first_letter_text("\u{2007}bc"), Some("\u{2007}b"));
    }

    #[test]
    fn white_space_after_preceding_punctuation_cancels_the_first_letter() {
        for text in [
            "( abc",
            "(\u{A0}abc",
            "(\u{3000}abc",
            "(\tabc",
            "( a ) bc",
            ". abc",
            "( ( abc",
            ") abc",
            "(\u{2028}b",
            " ( abc",
        ] {
            assert_eq!(range(text), None, "{text:?}");
        }
    }

    #[test]
    fn following_punctuation_stops_at_white_space() {
        assert_eq!(first_letter_text("a . bc"), Some("a"));
        assert_eq!(first_letter_text("a)) . bc"), Some("a))"));
        assert_eq!(first_letter_text("a)). bc"), Some("a))."));
        assert_eq!(first_letter_text("a\u{A0}) bc"), Some("a"));
    }

    #[test]
    fn no_letter_means_no_first_letter() {
        for text in ["", " ", "   ", "...", "\u{2026}", "(", "?", "( (", "\u{A0}"] {
            assert_eq!(range(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_first_line_must_hold_the_letter() {
        // A preserved segment break or `<br>` ends the first formatted line.
        assert_eq!(range("\n abc"), None);
        assert_eq!(range("(\nabc"), None);
        assert_eq!(range(" \nabc"), None);
        assert_eq!(range("\r\nabc"), None);
        assert_eq!(range("\rabc"), None);
        assert_eq!(first_letter_text("a\r."), Some("a"));
        assert_eq!(first_letter_text("a\n."), Some("a"));
        assert_eq!(first_letter_text("a.\nb"), Some("a."));
    }

    /// UAX #29 GB9b joins a Prepend character to a following U+FFFC; the
    /// atomic inline still ends the first-letter text (rule 6).
    #[test]
    fn a_stop_inside_a_cluster_ends_the_first_letter() {
        assert_eq!(range("\u{600}\u{FFFC}.bc"), Some((0, 2)));
        assert_eq!(range("\u{6DD}\u{FFFC}"), Some((0, 2)));
        assert_eq!(range("\u{110BD}\u{FFFC}.bc"), Some((0, 4)));
        assert_eq!(range("\u{600}\r.bc"), Some((0, 2)));
        assert_eq!(range("a\u{600}\u{FFFC}"), Some((0, 1)));
        assert_eq!(range("(\u{600}\u{FFFC}b"), Some((0, 3)));
        assert_eq!(cut_before_stop("\u{600}\u{FFFC}"), ("\u{600}", true));
        assert_eq!(cut_before_stop("\r\n"), ("\r", true));
        assert_eq!(cut_before_stop("e\u{301}"), ("e\u{301}", false));
    }

    #[test]
    fn an_atomic_inline_before_the_letter_cancels_it() {
        assert_eq!(range("\u{FFFC}abc"), None);
        assert_eq!(range("(\u{FFFC}abc"), None);
        assert_eq!(range(" \u{FFFC}abc"), None);
        assert_eq!(first_letter_text("a\u{FFFC}."), Some("a"));
        assert_eq!(first_letter_text("a.\u{FFFC}"), Some("a."));
    }

    /// No input may panic, and every result lies on character boundaries in
    /// order.
    #[test]
    fn every_prefix_and_suffix_is_safe() {
        let corpus = "  \u{3000}(\u{301}\u{201E}\u{1F468}\u{200D}\u{1F469}).\u{FFFC}é\r\n\
                      \u{915}\u{94D}\u{937}\u{93F}\u{2028}x\u{10400}\"\u{AB}, \u{600}\
                      \u{FFFC}\u{600}";
        let boundaries: Vec<usize> = corpus
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(corpus.len()))
            .collect();
        for &from in &boundaries {
            for &to in boundaries.iter().filter(|&&to| to >= from) {
                let text = &corpus[from..to];
                if let Some(r) = extract_first_letter(text) {
                    assert!(r.first_letter_start < r.first_letter_end, "{text:?}");
                    assert!(r.first_letter_end <= text.len(), "{text:?}");
                    assert!(text.is_char_boundary(r.first_letter_start), "{text:?}");
                    assert!(text.is_char_boundary(r.first_letter_end), "{text:?}");
                }
            }
        }
    }

    #[test]
    fn long_runs_are_read_once() {
        let mut text = "(".repeat(100_000);
        text.push('a');
        text.push_str(&".".repeat(100_000));
        text.push_str(" rest");
        assert_eq!(range(&text), Some((0, 200_001)));
        let spaces = " ".repeat(200_000);
        assert_eq!(range(&spaces), None);
    }
}

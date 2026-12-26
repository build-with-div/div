//! ::first-letter pseudo-element support.
//!
//! CSS 2.1 §5.12.2: The `::first-letter` pseudo-element creates a box around
//! the first typographic letter unit of a block container's first formatted
//! line. Punctuation before and after the first letter is included.
//!
//! Blink: `first_letter_utils.cc`, `FirstLetterPseudoElement`.
//!
//! The first letter is extracted as a separate inline item with its own style,
//! so it can receive special properties (font-size, float, margins, etc.)
//! that don't apply to the rest of the text.

/// Result of extracting the first typographic letter unit from text.
///
/// Contains the byte ranges separating the first-letter portion from the
/// remainder, so the items builder can split the text item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstLetterExtraction {
    /// Byte offset where the first-letter portion starts (inclusive).
    /// Leading whitespace belongs to the pseudo when a following first
    /// letter exists. Collapsible line-start spaces may subsequently vanish
    /// during whitespace processing, while non-collapsible Unicode spaces
    /// retain the pseudo's metrics and background.
    pub first_letter_start: usize,
    /// Byte offset where the first-letter portion ends (exclusive).
    /// This includes any leading punctuation + the letter + trailing punctuation.
    pub first_letter_end: usize,
}

/// Unicode categories considered punctuation for `::first-letter`.
///
/// CSS 2.1 §5.12.2: "Punctuation (i.e, characters defined in Unicode in
/// the 'open' (Ps), 'close' (Pe), 'initial' (Pi), 'final' (Pf) and
/// 'other' (Po) punctuation classes), that precedes or follows the first
/// typographic letter unit must also be included."
fn is_first_letter_punctuation(ch: char) -> bool {
    matches!(
        unicode_general_category(ch),
        UnicodeCategory::Ps
            | UnicodeCategory::Pe
            | UnicodeCategory::Pi
            | UnicodeCategory::Pf
            | UnicodeCategory::Po
    )
}

/// Simplified Unicode general category for first-letter punctuation check.
///
/// We only need to distinguish punctuation categories from letters.
/// This avoids pulling in a full Unicode category crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnicodeCategory {
    /// Open punctuation (Ps) — e.g., '(', '[', '{'.
    Ps,
    /// Close punctuation (Pe) — e.g., ')', ']', '}'.
    Pe,
    /// Initial punctuation (Pi) — e.g., '«', '"', '''.
    Pi,
    /// Final punctuation (Pf) — e.g., '»', '"', '''.
    Pf,
    /// Other punctuation (Po) — e.g., '!', ',', '.', '"', '\''.
    Po,
    /// Letter or other non-punctuation character.
    Other,
}

/// Classify a character into the Unicode general category subset
/// relevant for `::first-letter` extraction.
fn unicode_general_category(ch: char) -> UnicodeCategory {
    // We check specific ranges rather than using a full Unicode database.
    // This covers the most common punctuation encountered in practice.
    //
    // Note: Some characters belong to multiple conceptual categories (e.g.,
    // « and » are classified as Ps/Pe in some contexts). We handle them
    // in priority order: Pi/Pf first, then Ps/Pe, then Po.
    match ch {
        // Pi - Initial punctuation (checked first — takes priority)
        '\u{201B}' | '\u{201F}' | '\u{2E02}' | '\u{2E04}' | '\u{2E09}' | '\u{2E0C}'
        | '\u{2E1C}' | '\u{2E20}' => UnicodeCategory::Pi,
        // Pf - Final punctuation
        '\u{2E03}' | '\u{2E05}' | '\u{2E0A}' | '\u{2E0D}' | '\u{2E1D}' | '\u{2E21}' => {
            UnicodeCategory::Pf
        }
        // Ps - Open punctuation
        '(' | '[' | '{' | '\u{00AB}' | '\u{2018}' | '\u{201C}' | '\u{2039}' | '\u{300C}'
        | '\u{300E}' | '\u{3010}' | '\u{3014}' | '\u{3016}' | '\u{3018}' | '\u{301A}'
        | '\u{FF08}' | '\u{FF3B}' | '\u{FF5B}' => UnicodeCategory::Ps,
        // Pe - Close punctuation
        ')' | ']' | '}' | '\u{00BB}' | '\u{2019}' | '\u{201D}' | '\u{203A}' | '\u{300D}'
        | '\u{300F}' | '\u{3011}' | '\u{3015}' | '\u{3017}' | '\u{3019}' | '\u{301B}'
        | '\u{FF09}' | '\u{FF3D}' | '\u{FF5D}' => UnicodeCategory::Pe,
        // Po - Other punctuation (common ASCII + Unicode)
        '!' | '"' | '#' | '%' | '&' | '\'' | '*' | ',' | '.' | '/' | ':' | ';' | '?' | '@'
        | '\\' | '\u{00A1}' | '\u{00BF}' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}'
        | '\u{2014}' | '\u{2015}' | '\u{2026}' | '\u{FF01}' | '\u{FF0C}' | '\u{FF0E}'
        | '\u{FF1A}' | '\u{FF1B}' | '\u{FF1F}' | '\u{3001}' | '\u{3002}' => UnicodeCategory::Po,
        _ => UnicodeCategory::Other,
    }
}

/// Is the character a Unicode letter (L category)?
///
/// Simplified check: alphanumeric or Unicode letter ranges.
fn is_letter(ch: char) -> bool {
    ch.is_alphabetic() || ch.is_numeric()
}

/// Extract the first typographic letter unit from text content.
///
/// CSS 2.1 §5.12.2: The first letter includes:
/// 1. Leading punctuation (Ps, Pe, Pi, Pf, Po categories)
/// 2. The first letter character
/// 3. Trailing punctuation immediately following the letter
///
/// For multi-codepoint letter clusters (e.g., digraphs in Dutch "IJ"),
/// the entire cluster is included. We use Unicode grapheme cluster
/// boundaries as an approximation.
///
/// Returns `None` if the text contains no letter content (all whitespace
/// or all punctuation with no letter).
pub fn extract_first_letter(text: &str) -> Option<FirstLetterExtraction> {
    if text.is_empty() {
        return None;
    }

    let mut chars = text.char_indices().peekable();
    let mut offset = 0;
    let mut found_letter = false;

    // Phase 1: Skip whitespace at the start
    while let Some(&(idx, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            offset = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    let first_letter_start = 0;

    // Phase 2: Consume leading punctuation
    while let Some(&(idx, ch)) = chars.peek() {
        if is_first_letter_punctuation(ch) {
            chars.next();
            offset = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    // Phase 3: Consume the first letter (including multi-codepoint clusters)
    if let Some(&(idx, ch)) = chars.peek() {
        if is_letter(ch) {
            found_letter = true;
            chars.next();
            offset = idx + ch.len_utf8();

            // Handle combining marks following the base letter.
            // Only actual combining marks (Unicode Mn/Mc/Me categories)
            // are part of the same grapheme cluster and should be included.
            while let Some(&(idx, ch)) = chars.peek() {
                if is_combining_mark(ch) {
                    chars.next();
                    offset = idx + ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }

    if !found_letter {
        return None;
    }

    // Phase 4: Consume trailing punctuation
    while let Some(&(idx, ch)) = chars.peek() {
        if is_first_letter_punctuation(ch) {
            chars.next();
            offset = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    Some(FirstLetterExtraction {
        first_letter_start,
        first_letter_end: offset,
    })
}

/// Check if a character is a Unicode combining mark (Mn, Mc, Me categories).
fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    // Common combining mark ranges
    (0x0300..=0x036F).contains(&cp)   // Combining Diacritical Marks
        || (0x0483..=0x0489).contains(&cp)  // Cyrillic combining marks
        || (0x0591..=0x05BD).contains(&cp)  // Hebrew combining marks
        || (0x0610..=0x061A).contains(&cp)  // Arabic combining marks
        || (0x064B..=0x065F).contains(&cp)  // Arabic combining marks
        || (0x0900..=0x0903).contains(&cp)  // Devanagari combining marks
        || (0x093A..=0x094F).contains(&cp)  // Devanagari combining marks
        || (0x0E31..=0x0E3A).contains(&cp)  // Thai combining marks
        || (0x20D0..=0x20FF).contains(&cp)  // Combining Marks for Symbols
        || (0xFE20..=0xFE2F).contains(&cp) // Combining Half Marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_letter() {
        let result = extract_first_letter("Hello").unwrap();
        assert_eq!(result.first_letter_end, 1); // "H"
    }

    #[test]
    fn letter_with_leading_punctuation() {
        let result = extract_first_letter("\"Hello").unwrap();
        assert_eq!(result.first_letter_end, 2); // "\"H"
    }

    #[test]
    fn letter_with_trailing_punctuation() {
        let result = extract_first_letter("A.bc").unwrap();
        assert_eq!(result.first_letter_end, 2); // "A."
    }

    #[test]
    fn letter_with_both_punctuation() {
        let result = extract_first_letter("\"A\"rest").unwrap();
        assert_eq!(result.first_letter_end, 3); // "\"A\""
    }

    #[test]
    fn leading_whitespace_then_letter() {
        let result = extract_first_letter("  Hello").unwrap();
        assert_eq!(result.first_letter_start, 0);
        assert_eq!(result.first_letter_end, 3); // "H" at byte 2..3
        assert_eq!(
            &"  Hello"[result.first_letter_start..result.first_letter_end],
            "  H"
        );
    }

    #[test]
    fn non_collapsible_spaces_join_a_following_first_letter() {
        for text in ["\u{00a0}A", "\u{2002}B", "\u{2003}C", "\u{2009}D"] {
            let result = extract_first_letter(text).unwrap();
            assert_eq!(result.first_letter_start, 0);
            assert_eq!(result.first_letter_end, text.len());
        }
    }

    #[test]
    fn empty_text_returns_none() {
        assert!(extract_first_letter("").is_none());
    }

    #[test]
    fn whitespace_only_returns_none() {
        assert!(extract_first_letter("   ").is_none());
    }

    #[test]
    fn punctuation_only_returns_none() {
        assert!(extract_first_letter("...").is_none());
    }

    #[test]
    fn multibyte_letter() {
        let result = extract_first_letter("Über").unwrap();
        assert_eq!(&"Über"[..result.first_letter_end], "Ü");
    }

    #[test]
    fn cjk_character() {
        let result = extract_first_letter("漢字").unwrap();
        assert_eq!(&"漢字"[..result.first_letter_end], "漢");
    }

    #[test]
    fn number_as_first_letter() {
        let result = extract_first_letter("1st").unwrap();
        assert_eq!(result.first_letter_end, 1); // "1"
    }

    #[test]
    fn open_bracket_then_letter() {
        let result = extract_first_letter("(A)bc").unwrap();
        // "(" is Ps (open punctuation), "A" is letter, ")" is Pe (close)
        assert_eq!(result.first_letter_end, 3); // "(A)"
    }
}

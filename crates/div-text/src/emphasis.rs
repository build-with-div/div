//! Text emphasis mark resolution — CSS Text Decoration Module Level 3 §3.
//!
//! Source: Blink `text_decoration_info.cc`, `emphasis_mark_info.cc`.
//! Spec: <https://www.w3.org/TR/css-text-decor-3/#text-emphasis-style-property>

/// Checks whether emphasis marks should be applied to a character.
///
/// Per CSS Text Decoration Level 3 §3.4, emphasis marks are drawn for
/// every typographic character unit except:
/// - Whitespace (Unicode general category Zs, plus U+0009 tab)
/// - Control characters (Cc)
/// - Format characters (Cf), except for soft hyphen (U+00AD)
/// - Line and paragraph separators (Zl, Zp)
///
/// Blink: `ShouldDrawEmphasisMark()` in `text_decoration_info.cc`.
pub fn should_draw_emphasis_mark(ch: char) -> bool {
    if ch == '\u{00AD}' {
        // Soft hyphen: draw emphasis mark (Blink special-case).
        return true;
    }

    match unicode_general_category(ch) {
        // Skip whitespace separators (Zs), control (Cc), format (Cf),
        // line sep (Zl), paragraph sep (Zp).
        GeneralCategory::SpaceSeparator
        | GeneralCategory::Control
        | GeneralCategory::Format
        | GeneralCategory::LineSeparator
        | GeneralCategory::ParagraphSeparator => false,
        _ => true,
    }
}

/// Minimal Unicode General Category classification for emphasis mark filtering.
///
/// We only need to distinguish the categories relevant to `should_draw_emphasis_mark`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GeneralCategory {
    SpaceSeparator,
    LineSeparator,
    ParagraphSeparator,
    Control,
    Format,
    Other,
}

/// Classifies a character into the relevant Unicode General Category.
///
/// This is a simplified classifier covering the ranges needed for emphasis
/// mark filtering. Full Unicode data tables are not required here.
fn unicode_general_category(ch: char) -> GeneralCategory {
    let cp = ch as u32;

    // Cc: C0 controls (U+0000–U+001F) and C1 controls (U+007F–U+009F)
    if cp <= 0x001F || (0x007F..=0x009F).contains(&cp) {
        return GeneralCategory::Control;
    }

    // Zl: Line Separator (U+2028)
    if cp == 0x2028 {
        return GeneralCategory::LineSeparator;
    }

    // Zp: Paragraph Separator (U+2029)
    if cp == 0x2029 {
        return GeneralCategory::ParagraphSeparator;
    }

    // Zs: Space Separator
    // Covers ASCII space, no-break space, and Unicode space characters.
    if is_space_separator(cp) {
        return GeneralCategory::SpaceSeparator;
    }

    // Cf: Format characters
    if is_format_char(cp) {
        return GeneralCategory::Format;
    }

    GeneralCategory::Other
}

/// Returns `true` if the code point is in Unicode General Category Zs.
fn is_space_separator(cp: u32) -> bool {
    matches!(
        cp,
        0x0020  // SPACE
        | 0x00A0  // NO-BREAK SPACE
        | 0x1680  // OGHAM SPACE MARK
        | 0x2000
            ..=0x200A  // EN QUAD through HAIR SPACE
        | 0x202F  // NARROW NO-BREAK SPACE
        | 0x205F  // MEDIUM MATHEMATICAL SPACE
        | 0x3000 // IDEOGRAPHIC SPACE
    )
}

/// Returns `true` if the code point is in Unicode General Category Cf.
fn is_format_char(cp: u32) -> bool {
    matches!(
        cp,
        0x00AD  // SOFT HYPHEN
        | 0x0600..=0x0605  // Arabic number sign, etc.
        | 0x061C  // ARABIC LETTER MARK
        | 0x06DD  // ARABIC END OF AYAH
        | 0x070F  // SYRIAC ABBREVIATION MARK
        | 0x0890..=0x0891  // Arabic pound/piastre marks
        | 0x08E2  // ARABIC DISPUTED END OF AYAH
        | 0x180E  // MONGOLIAN VOWEL SEPARATOR
        | 0x200B..=0x200F  // ZWSP, ZWNJ, ZWJ, LRM, RLM
        | 0x202A..=0x202E  // Bidi overrides
        | 0x2060..=0x2064  // Word joiner, invisible operators
        | 0x2066..=0x206F  // Bidi isolates + deprecated formatting
        | 0xFEFF  // BOM / ZWNBSP
        | 0xFFF9..=0xFFFB  // Interlinear annotation anchors
        | 0x110BD | 0x110CD  // Kaithi number signs
        | 0x13430..=0x1343F  // Egyptian hieroglyph formatting
        | 0x1BCA0..=0x1BCA3  // Shorthand format controls
        | 0x1D173..=0x1D17A  // Musical symbol formatting
        | 0xE0001  // LANGUAGE TAG
        | 0xE0020..=0xE007F  // TAG characters
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── should_draw_emphasis_mark ──────────────────────────────────

    #[test]
    fn draw_on_letters() {
        assert!(should_draw_emphasis_mark('A'));
        assert!(should_draw_emphasis_mark('漢'));
        assert!(should_draw_emphasis_mark('α'));
        assert!(should_draw_emphasis_mark('Я'));
    }

    #[test]
    fn draw_on_digits() {
        assert!(should_draw_emphasis_mark('0'));
        assert!(should_draw_emphasis_mark('9'));
    }

    #[test]
    fn draw_on_punctuation() {
        assert!(should_draw_emphasis_mark('!'));
        assert!(should_draw_emphasis_mark('。'));
    }

    #[test]
    fn skip_ascii_space() {
        assert!(!should_draw_emphasis_mark(' '));
    }

    #[test]
    fn skip_tab() {
        assert!(!should_draw_emphasis_mark('\t'));
    }

    #[test]
    fn skip_newline() {
        assert!(!should_draw_emphasis_mark('\n'));
    }

    #[test]
    fn skip_no_break_space() {
        assert!(!should_draw_emphasis_mark('\u{00A0}'));
    }

    #[test]
    fn skip_ideographic_space() {
        assert!(!should_draw_emphasis_mark('\u{3000}'));
    }

    #[test]
    fn skip_zero_width_space() {
        assert!(!should_draw_emphasis_mark('\u{200B}'));
    }

    #[test]
    fn skip_zero_width_joiner() {
        assert!(!should_draw_emphasis_mark('\u{200D}'));
    }

    #[test]
    fn skip_bom() {
        assert!(!should_draw_emphasis_mark('\u{FEFF}'));
    }

    #[test]
    fn skip_line_separator() {
        assert!(!should_draw_emphasis_mark('\u{2028}'));
    }

    #[test]
    fn skip_paragraph_separator() {
        assert!(!should_draw_emphasis_mark('\u{2029}'));
    }

    #[test]
    fn soft_hyphen_draws() {
        // Special case: soft hyphen is Cf but should draw emphasis mark.
        assert!(should_draw_emphasis_mark('\u{00AD}'));
    }

    #[test]
    fn skip_left_to_right_mark() {
        assert!(!should_draw_emphasis_mark('\u{200E}'));
    }

    #[test]
    fn skip_right_to_left_mark() {
        assert!(!should_draw_emphasis_mark('\u{200F}'));
    }

    #[test]
    fn draw_on_emoji() {
        assert!(should_draw_emphasis_mark('😊'));
    }
}

//! How much of a text one line has to look through for its wrap.
//!
//! A line needs the soft wrap opportunities only as far as the first one that
//! doesn't fit. Looking for them in all of the text that is left makes the
//! time for a text grow with the square of its length, so a line looks at a
//! piece of it, and at a longer one if that fits altogether.

/// The bytes a line looks at first; more than most lines hold.
pub(super) const FIRST_PIECE: usize = 256;

/// How much longer the next piece is, when everything in one fits.
pub(super) const GROWTH: usize = 4;

/// The end of a piece of `text` of `at_least` bytes, or all of `text`.
///
/// Every opportunity inside the piece is one of `text`, and none is missing.
/// The rules that find them read forward, but for three: whether an
/// apostrophe or a solidus divides a word depends on what follows it, up to
/// the next white space for a solidus, and a dictionary divides whole words.
/// So a piece ends after white space, or, in a text that has none, after an
/// ideograph or a Hiragana letter, each a word of its own.
pub(super) fn end_of_piece(text: &str, at_least: usize) -> usize {
    if at_least >= text.len() {
        return text.len();
    }
    let mut start = at_least;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let mut solidus_in_word = text[..start]
        .rsplit(char::is_whitespace)
        .next()
        .is_some_and(|word| word.contains('/'));
    for (offset, character) in text[start..].char_indices() {
        let end = start + offset + character.len_utf8();
        match character {
            ' ' | '\t' | '\n' => return end,
            '/' => solidus_in_word = true,
            '\u{3040}'..='\u{309f}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
                if !solidus_in_word =>
            {
                return end;
            }
            _ if character.is_whitespace() => solidus_in_word = false,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::super::line_breaker::find_break_opportunities;
    use super::*;
    use div_style::{LineBreak, OverflowWrap, WordBreak};

    const TEXTS: &[&str] = &[
        "The quick brown fox (it's said) jumps over the lazy dog's back, e.g. well-known.",
        "see https://example.com/a-b/c-d?e=f/g and http://x/y then a/b or and/or  two  spaces ",
        "l'été d\u{2019}un rock 'n' roll \u{2019}twas 'quoted' 3.14 $5,000 50% \u{2014} dash\u{2026}",
        "東京都は日本の首都です。人口は約1400万人で、世界最大の都市圏の一つ「首都圏」を形成している。",
        "和/或漢字文字/漢字文字http://漢字/漢字漢字漢字 漢字/a漢字",
        "ひらがなとカタカナーのテキスト、ぁぃぅとッャュョを含む々〻文章ー",
        "한국어 텍스트는 띄어쓰기를 합니다. 줄바꿈도 됩니다",
        "co\u{ad}oper\u{ad}ation auto\u{ad}matic zero\u{200b}width no\u{a0}break\u{2060}joined",
        "ภาษาไทยไม่มีช่องว่าง ระหว่างคำ",
        "emoji 👩\u{200d}👩\u{200d}👧 🇩🇪🇫🇷🇯🇵 👍🏽 e\u{301} \u{301}x a\u{3000}b\ttab\nline",
        "שלום עולם (abc) مرحبا بالعالم 123-456",
    ];

    #[test]
    fn a_piece_has_the_opportunities_of_the_whole_text() {
        let word_breaks = [
            WordBreak::Normal,
            WordBreak::BreakAll,
            WordBreak::KeepAll,
            WordBreak::BreakWord,
        ];
        let line_breaks = [
            LineBreak::Auto,
            LineBreak::Loose,
            LineBreak::Strict,
            LineBreak::Anywhere,
            LineBreak::AfterWhiteSpace,
        ];
        let mut pieces = 0;
        for text in TEXTS.iter().copied().chain([TEXTS.concat().as_str()]) {
            for word_break in word_breaks {
                for line_break in line_breaks {
                    let find = |text: &str| {
                        find_break_opportunities(text, word_break, OverflowWrap::Normal, line_break)
                    };
                    let whole = find(text);
                    for at_least in 0..text.len() {
                        let end = end_of_piece(text, at_least);
                        assert!(end >= at_least);
                        pieces += usize::from(end < text.len());
                        let expected: Vec<usize> =
                            whole.iter().copied().filter(|&at| at < end).collect();
                        assert_eq!(
                            find(&text[..end]),
                            expected,
                            "{word_break:?} {line_break:?} {:?} of {text:?}",
                            &text[..end]
                        );
                    }
                }
            }
        }
        assert!(pieces > 1000, "only {pieces} pieces were shorter");
    }

    #[test]
    fn a_piece_ends_soon_after_its_least_length() {
        assert_eq!(end_of_piece("one two three", 1), 4);
        assert_eq!(end_of_piece("one two three", 4), 8);
        assert_eq!(end_of_piece("one two three", 9), 13);
        assert_eq!(end_of_piece("one", 3), 3);
        // Inside a character, and without any white space.
        assert_eq!(end_of_piece("漢字漢字", 4), 9);
        // What follows can still change the opportunity after a solidus.
        assert_eq!(end_of_piece("漢/字漢字", 4), 13);
    }
}

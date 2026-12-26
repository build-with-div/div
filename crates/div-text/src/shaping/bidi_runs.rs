//! The bidi runs of a text that is about to be shaped (UAX #9).
//!
//! Most callers have split their text into runs of one level already. Those
//! that shape a whole string (the text of a browser control, an alternative
//! text, SVG text) rely on this split. It needs no data file, so it is the
//! same on every platform; Skia's ICU iterator needs `icudtl.dat` on Windows,
//! where it is missing, and then gives no runs.

use unicode_bidi::{BidiInfo, Level};

/// Runs of one embedding level in logical order. It starts before the first
/// run: `consume` moves to it.
pub(super) struct BidiRuns {
    /// Each run's end in bytes, and its level.
    runs: Vec<(usize, u8)>,
    /// How many runs were consumed.
    consumed: usize,
}

impl BidiRuns {
    /// The runs of `text` in a paragraph of the embedding `level`.
    pub(super) fn new(text: &str, level: u8) -> Self {
        let mut runs: Vec<(usize, u8)> = Vec::new();
        // No right-to-left letter, Arabic number or formatting character
        // comes before U+0590, so nothing leaves a left-to-right level.
        if text.is_empty() || (level % 2 == 0 && text.chars().all(|c| c < '\u{590}')) {
            runs.push((text.len(), level));
        } else {
            let base = Level::new(level).unwrap_or_else(|_| Level::ltr());
            let info = BidiInfo::new(text, Some(base));
            for paragraph in &info.paragraphs {
                let levels = info.reordered_levels(paragraph, paragraph.range.clone());
                for (index, _) in text[paragraph.range.clone()].char_indices() {
                    let start = paragraph.range.start + index;
                    let level = levels[start].number();
                    match runs.last_mut() {
                        Some((_, last)) if *last == level => {}
                        Some((end, _)) => {
                            *end = start;
                            runs.push((text.len(), level));
                        }
                        None => runs.push((text.len(), level)),
                    }
                }
            }
        }
        Self { runs, consumed: 0 }
    }

    pub(super) fn consume(&mut self) {
        self.consumed = (self.consumed + 1).min(self.runs.len());
    }

    /// The end of the current run, 0 before the first.
    pub(super) fn end_of_current_run(&self) -> usize {
        self.current().map_or(0, |(end, _)| end)
    }

    pub(super) fn at_end(&self) -> bool {
        self.consumed == self.runs.len()
    }

    pub(super) fn current_level(&self) -> u8 {
        self.current().map_or(0, |(_, level)| level)
    }

    fn current(&self) -> Option<(usize, u8)> {
        self.runs.get(self.consumed.checked_sub(1)?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::BidiRuns;

    fn runs(text: &str, level: u8) -> Vec<(usize, u8)> {
        let mut runs = BidiRuns::new(text, level);
        let mut out = Vec::new();
        assert_eq!(runs.end_of_current_run(), 0);
        while !runs.at_end() {
            runs.consume();
            out.push((runs.end_of_current_run(), runs.current_level()));
        }
        out
    }

    /// UAX #9: letters take the level of their direction (I1, I2), a number
    /// among right-to-left letters the next even one, and white space at the
    /// end that of the paragraph (L1).
    #[test]
    fn mixed_text_splits_into_levels() {
        assert_eq!(runs("one two", 0), [(7, 0)]);
        assert_eq!(runs("ab אב cd", 0), [(3, 0), (7, 1), (10, 0)]);
        assert_eq!(runs("אב 12 ג", 1), [(5, 1), (7, 2), (10, 1)]);
        assert_eq!(runs("ab ", 1), [(2, 2), (3, 1)]);
        assert_eq!(runs("", 0), [(0, 0)]);
    }

    /// The runs are those of ICU, which Skia links with its data on Linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn runs_are_those_of_icu() {
        use skia_safe::shaper::{RunIterator, Shaper};
        let texts = [
            "plain text, 12.5 %",
            "ab אב cd",
            "אב 12 ג",
            "אב 1,234.5 ג%",
            "abc العربية 123 def",
            "العربية ١٢٣ 456 (x)",
            "(אב) [cd] {ג}",
            "a\u{202e}bc\u{202c}d",
            "a\u{202b}bc 12\u{202c}d",
            "x\u{2067}אב c\u{2069}y",
            "x\u{2066}אב\u{2069}!",
            "\u{200f}abc\u{200e}",
            "tab\tאב\tcd \t ",
            "one\nאב two\n",
            "e\u{301}א\u{5b0}\u{200d}ב",
            "😀 אב 😀",
            "-5 אב +6 € 7",
            "   ",
            "אב   ",
        ];
        for text in texts {
            for level in 0..=3 {
                let mut icu = Shaper::new_icu_bidi_run_iterator(text, level)
                    .expect("Linux links ICU's data");
                let mut expected = Vec::new();
                while !icu.at_end() {
                    icu.consume();
                    expected.push((icu.end_of_current_run(), icu.current_level()));
                }
                assert_eq!(runs(text, level), expected, "{text:?} at level {level}");
            }
        }
    }
}

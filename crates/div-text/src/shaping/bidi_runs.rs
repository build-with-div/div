//! The bidi runs of a text that is about to be shaped (UAX #9).
//!
//! Most callers have split their text into runs of one level already. Those
//! that shape a whole string (the text of a browser control, an alternative
//! text, SVG text) rely on this split. It needs no data file, so it is the
//! same on every platform.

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
    /// The runs of `text` in a paragraph with the direction of `level`, whose
    /// own level is then 0 or 1.
    pub(super) fn new(text: &str, level: u8) -> Self {
        let level = level % 2;
        let mut runs: Vec<(usize, u8)> = Vec::new();
        // No right-to-left letter, Arabic number or formatting character
        // comes before U+0590, so nothing leaves a left-to-right level.
        if text.is_empty() || (level == 0 && text.chars().all(|c| c < '\u{590}')) {
            runs.push((text.len(), level));
        } else {
            let base = if level == 0 {
                Level::ltr()
            } else {
                Level::rtl()
            };
            let info = BidiInfo::new(text, Some(base));
            let mut levels: Vec<(usize, char, u8)> = Vec::with_capacity(text.len());
            for paragraph in &info.paragraphs {
                let range = paragraph.range.clone();
                let resolved = info.reordered_levels(paragraph, range.clone());
                for (index, character) in text[range.clone()].char_indices() {
                    let start = range.start + index;
                    levels.push((start, character, resolved[start].number()));
                }
            }
            // An embedding or its end shows nothing, so UAX #9 leaves its
            // level open (X9). ICU gives it that of the text it leads to.
            let mut following = level;
            for (_, character, level) in levels.iter_mut().rev() {
                if ('\u{202a}'..='\u{202e}').contains(character) {
                    *level = following;
                }
                following = *level;
            }
            for (start, _, level) in levels {
                if runs.last().is_none_or(|(_, last)| *last != level) {
                    if let Some((end, _)) = runs.last_mut() {
                        *end = start;
                    }
                    runs.push((text.len(), level));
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

    /// Recorded on 27 December 2026 from ICU's bidi iterator in Skia, in a
    /// build with ICU (rust-skia a31b86ba). Each entry is a run's end in
    /// bytes and its level, for paragraph levels 0 to 3.
    #[test]
    fn runs_are_those_recorded_from_icu() {
        let recorded = [
            ("plain text, 12.5 %", "18:0 | 16:2 18:1 | 18:0 | 16:2 18:1"),
            (
                "ab אב cd",
                "3:0 7:1 10:0 | 2:2 8:1 10:2 | 3:0 7:1 10:0 | 2:2 8:1 10:2",
            ),
            (
                "אב 12 ג",
                "5:1 7:2 10:1 | 5:1 7:2 10:1 | 5:1 7:2 10:1 | 5:1 7:2 10:1",
            ),
            (
                "אב 1,234.5 ג%",
                "5:1 12:2 15:1 16:0 | 5:1 12:2 16:1 | 5:1 12:2 15:1 16:0 | 5:1 12:2 16:1",
            ),
            (
                "abc العربية 123 def",
                "4:0 19:1 22:2 26:0 | 3:2 19:1 22:2 23:1 26:2 | 4:0 19:1 22:2 26:0 | 3:2 19:1 22:2 23:1 26:2",
            ),
            (
                "العربية ١٢٣ 456 (x)",
                "15:1 21:2 22:1 25:2 29:0 | 15:1 21:2 22:1 25:2 27:1 28:2 29:1 | 15:1 21:2 22:1 25:2 29:0 | 15:1 21:2 22:1 25:2 27:1 28:2 29:1",
            ),
            (
                "(אב) [cd] {ג}",
                "1:0 5:1 13:0 15:1 16:0 | 8:1 10:2 16:1 | 1:0 5:1 13:0 15:1 16:0 | 8:1 10:2 16:1",
            ),
            (
                "a\u{202e}bc\u{202c}d",
                "1:0 6:1 10:0 | 1:2 6:3 10:2 | 1:0 6:1 10:0 | 1:2 6:3 10:2",
            ),
            (
                "a\u{202b}bc 12\u{202c}d",
                "1:0 9:2 13:0 | 1:2 9:4 13:2 | 1:0 9:2 13:0 | 1:2 9:4 13:2",
            ),
            (
                "x\u{2067}אב c\u{2069}y",
                "4:0 9:1 10:2 14:0 | 4:2 9:3 10:4 14:2 | 4:0 9:1 10:2 14:0 | 4:2 9:3 10:4 14:2",
            ),
            (
                "x\u{2066}אב\u{2069}!",
                "4:0 8:3 12:0 | 1:2 4:1 8:3 12:1 | 4:0 8:3 12:0 | 1:2 4:1 8:3 12:1",
            ),
            (
                "\u{200f}abc\u{200e}",
                "3:1 9:0 | 3:1 9:2 | 3:1 9:0 | 3:1 9:2",
            ),
            (
                "tab\tאב\tcd \t ",
                "4:0 8:1 14:0 | 3:2 9:1 11:2 14:1 | 4:0 8:1 14:0 | 3:2 9:1 11:2 14:1",
            ),
            (
                "one\nאב two\n",
                "4:0 8:1 13:0 | 3:2 9:1 12:2 13:1 | 4:0 8:1 13:0 | 3:2 9:1 12:2 13:1",
            ),
            (
                "e\u{301}א\u{5b0}\u{200d}ב",
                "3:0 12:1 | 3:2 12:1 | 3:0 12:1 | 3:2 12:1",
            ),
            ("😀 אב 😀", "5:0 9:1 14:0 | 14:1 | 5:0 9:1 14:0 | 14:1"),
            (
                "-5 אב +6 € 7",
                "3:0 9:1 10:2 15:1 16:2 | 1:1 2:2 9:1 10:2 15:1 16:2 | 3:0 9:1 10:2 15:1 16:2 | 1:1 2:2 9:1 10:2 15:1 16:2",
            ),
            ("   ", "3:0 | 3:1 | 3:0 | 3:1"),
            ("אב   ", "4:1 7:0 | 7:1 | 4:1 7:0 | 7:1"),
        ];
        for (text, expected) in recorded {
            for (level, expected) in (0..=3).zip(expected.split(" | ")) {
                let listed: Vec<String> = runs(text, level)
                    .iter()
                    .map(|(end, level)| format!("{end}:{level}"))
                    .collect();
                assert_eq!(listed.join(" "), expected, "{text:?} at level {level}");
            }
        }
    }
}

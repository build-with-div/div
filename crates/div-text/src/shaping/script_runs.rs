//! The script runs of a text that is about to be shaped (UAX #24).
//!
//! Most callers have split their text into runs of one script already; those
//! that shape a whole string rely on this split. The Script property comes
//! from the `unicode-script` crate, so no other Unicode library is needed.
//!
//! Two refinements of UAX #24 are missing: a closing bracket does not take the
//! script of its opening one, and Script_Extensions are not looked at.

use unicode_script::{Script, UnicodeScript};

/// Runs of one script in logical order. It starts before the first run:
/// `consume` moves to it.
pub(super) struct ScriptRuns<'a> {
    text: &'a str,
    /// The end of the current run in bytes, 0 before the first.
    end: usize,
    script: Script,
}

impl<'a> ScriptRuns<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            end: 0,
            script: Script::Common,
        }
    }

    /// Moves to the next run. Common and inherited characters have no script
    /// of their own: they belong to the run they follow, and those that begin
    /// the text to the script that comes first.
    pub(super) fn consume(&mut self) {
        let start = self.end;
        self.end = self.text.len();
        self.script = Script::Common;
        for (index, character) in self.text[start..].char_indices() {
            let script = character.script();
            if matches!(script, Script::Common | Script::Inherited) || script == self.script {
                continue;
            }
            if self.script != Script::Common {
                self.end = start + index;
                return;
            }
            self.script = script;
        }
    }

    pub(super) fn end_of_current_run(&self) -> usize {
        self.end
    }

    pub(super) fn at_end(&self) -> bool {
        self.end == self.text.len()
    }

    /// The current run's script as an ISO 15924 tag.
    pub(super) fn current_script(&self) -> u32 {
        let name = self.script.short_name().as_bytes();
        u32::from_be_bytes([name[0], name[1], name[2], name[3]])
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptRuns;

    fn runs(text: &str) -> Vec<(usize, u32)> {
        let mut runs = ScriptRuns::new(text);
        let mut out = Vec::new();
        while !runs.at_end() {
            runs.consume();
            out.push((runs.end_of_current_run(), runs.current_script()));
        }
        out
    }

    fn listed(text: &str) -> String {
        let runs: Vec<String> = runs(text)
            .iter()
            .map(|(end, script)| {
                let tag = script.to_be_bytes().map(char::from);
                format!("{end}:{}", String::from_iter(tag))
            })
            .collect();
        runs.join(" ")
    }

    /// UAX #24: punctuation, digits and marks go with the script before them,
    /// or with the first one if nothing comes before.
    #[test]
    fn common_and_inherited_characters_join_a_script() {
        assert_eq!(listed("abc, 12 где!"), "8:Latn 15:Cyrl");
        assert_eq!(listed("(1) \u{301}א."), "9:Hebr");
        assert_eq!(listed("\u{301} 12"), "5:Zyyy");
        assert_eq!(listed(""), "");
    }

    /// Recorded on 27 December 2026 from Skia's script iterator in a build
    /// with ICU (rust-skia a31b86ba). Each entry is a run's end in bytes and
    /// its script.
    #[test]
    fn runs_are_those_recorded_from_skia() {
        let recorded = [
            ("plain text, 12.5 %", "18:Latn"),
            ("ab אב cd", "3:Latn 8:Hebr 10:Latn"),
            ("...abc", "6:Latn"),
            ("12 34", "5:Zyyy"),
            ("  (א) abc ", "7:Hebr 11:Latn"),
            ("\u{301}a\u{301}б", "5:Latn 7:Cyrl"),
            ("漢字かなカナ, ー한글", "6:Hani 12:Hira 23:Kana 29:Hang"),
            ("日本語 text です", "10:Hani 15:Latn 21:Hira"),
            ("العربية ١٢٣ 456 (x)", "27:Arab 29:Latn"),
            (
                "हिन\u{94d}दी १२। द\u{947}वनागरी॥ ব\u{9be}ংল\u{9be}",
                "57:Deva 72:Beng",
            ),
            ("😀 a 😀 я 😀", "12:Latn 19:Cyrl"),
            ("ไทย ลาว ລາວ", "20:Thai 29:Laoo"),
            ("a\u{200d}b\u{200c}ג", "8:Latn 10:Hebr"),
            ("x\u{378}y", "1:Latn 3:Zzzz 4:Latn"),
            ("\u{378}", "2:Zzzz"),
            ("ελληνικά and кириллица", "17:Grek 21:Latn 39:Cyrl"),
            ("🇦🇧", "8:Zyyy"),
            ("e\u{301}א\u{5b0}\u{200d}ב", "3:Latn 12:Hebr"),
            ("ʻokina µ Ω K", "11:Latn 14:Grek 15:Latn"),
        ];
        for (text, expected) in recorded {
            assert_eq!(listed(text), expected, "{text:?}");
        }
    }
}

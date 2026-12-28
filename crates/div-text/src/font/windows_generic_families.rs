//! The installed Windows family behind each CSS generic font family.
//!
//! CSS Fonts 4, §2.1.5 (Generic font families), makes a generic family an
//! alias for a font family installed on the system. The Windows font manager
//! knows no generic names, so on Windows this table answers for it: for each
//! generic keyword, the family that Chrome 147 on Windows draws Latin text in,
//! or nothing when Chrome leaves the keyword unresolved, so that the next
//! family of the list, or the default family, applies (§2.1, `font-family`).
//!
//! Every entry is read from one recording:
//! `tests/fidelity/fixtures/generic-families-windows-v1/chromium-windows.json`,
//! made by `tools/qualification/capture_generic_families_windows_oracle.py`
//! with Chrome 147.0.7727.50 on Windows 10.0.26300, en-US. Its `results` rows
//! with `sample: "latin"` (the text `Hamburgefonstiv 0123`) give the family;
//! the other samples, which show the fallback of each script, are not
//! modelled here.

/// One generic keyword and the installed family Chrome 147 on Windows uses for
/// it, or `None` when it leaves the keyword unresolved.
///
/// The keywords are spelt as `generic_family_name` in `collection.rs` writes
/// them: lowercase, and `fangsong` without the `generic()` function of CSS
/// Fonts 4, §2.1.2, as Chrome 147 also computes it.
///
/// Keywords that map to a family (the Latin row of the recording names it):
///
/// - `serif`: Times New Roman. That is also the default family, the row with
///   no `font-family`, but `serif` differs from the default elsewhere in the
///   recording (`lang=zh-CN` CJK text uses Noto Serif SC, not Noto Sans SC), so
///   Chrome does map the keyword. §2.1.5 requires `serif` to map to a font.
/// - `sans-serif`: Arial. §2.1.5 requires it to map to a font.
/// - `monospace`: Consolas. §2.1.5 requires it to map to a font; the
///   recording's `sizes` rows also give it Chrome's smaller monospace size.
/// - `cursive`: Comic Sans MS.
/// - `fantasy`: Impact.
/// - `system-ui`: Segoe UI.
/// - `math`: Cambria Math.
/// - `fangsong`: FangSong.
///
/// Keywords left unresolved. In each, every one of the sixteen samples uses
/// the same fonts, with the same width, as the row with no `font-family`:
///
/// - `ui-serif`, `ui-sans-serif`, `ui-rounded`: §2.1.5 notes that these are
///   not expected to map to any font on a platform without an appropriate
///   system font.
/// - `ui-monospace`: the same note in §2.1.5; and in the recording's `sizes`
///   rows a `font-family: ui-monospace` block keeps the 16px default size,
///   where `monospace` gets 13px, so Chrome does not treat it as `monospace`.
/// - `emoji`: not a generic family of CSS Fonts 4 (§2.1.2 does not list it),
///   though Chrome 147 parses and computes it. The recording has no emoji
///   text, so it shows only that Chrome adds no family for the other scripts.
const GENERIC_FAMILIES: [(&str, Option<&str>); 13] = [
    ("serif", Some("Times New Roman")),
    ("sans-serif", Some("Arial")),
    ("monospace", Some("Consolas")),
    ("cursive", Some("Comic Sans MS")),
    ("fantasy", Some("Impact")),
    ("system-ui", Some("Segoe UI")),
    ("ui-serif", None),
    ("ui-sans-serif", None),
    ("ui-monospace", None),
    ("ui-rounded", None),
    ("math", Some("Cambria Math")),
    ("emoji", None),
    ("fangsong", Some("FangSong")),
];

/// The installed Windows family for the generic family keyword `name`, as
/// Chrome 147 on Windows resolves it, or `None`.
///
/// `None` means either that `name` is no generic keyword, or that Chrome
/// leaves the keyword unresolved (see `GENERIC_FAMILIES`); in both cases the
/// caller goes on to the next family of the list (CSS Fonts 4, §2.1).
///
/// `name` is compared byte for byte with the lowercase keywords the caller
/// writes for a generic family. A family name the author wrote in another
/// case, such as `"Serif"`, is a family name and not a keyword (§2.1.1), so it
/// is not a generic here. The lookup makes at most thirteen comparisons, each
/// bounded by the length of a keyword, and cannot panic on any `str`.
pub(super) fn family_for_generic(name: &str) -> Option<&'static str> {
    GENERIC_FAMILIES
        .iter()
        .find(|(keyword, _)| *keyword == name)
        .and_then(|(_, family)| *family)
}

#[cfg(test)]
mod tests {
    use super::{family_for_generic, GENERIC_FAMILIES};
    use std::path::Path;

    /// The generic keywords `generic_family_name` in `collection.rs` writes.
    const KEYWORDS: [&str; 13] = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "ui-serif",
        "ui-sans-serif",
        "ui-monospace",
        "ui-rounded",
        "math",
        "emoji",
        "fangsong",
    ];

    /// A JSON value, as much of JSON as the recording uses.
    #[derive(Debug, PartialEq)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("the object has no {key:?}")),
                other => panic!("{other:?} is not an object"),
            }
        }

        fn list(&self) -> &[Json] {
            match self {
                Json::List(items) => items,
                other => panic!("{other:?} is not a list"),
            }
        }

        fn text(&self) -> Option<&str> {
            match self {
                Json::Text(text) => Some(text),
                _ => None,
            }
        }
    }

    /// A reader of JSON text (RFC 8259), for the recording only.
    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn parse(text: &str) -> Json {
            let mut reader = Reader {
                bytes: text.as_bytes(),
                at: 0,
            };
            let value = reader.value();
            reader.space();
            assert_eq!(reader.at, reader.bytes.len(), "text after the JSON value");
            value
        }

        fn space(&mut self) {
            while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.at += 1;
            }
        }

        fn next(&mut self) -> u8 {
            let byte = *self
                .bytes
                .get(self.at)
                .unwrap_or_else(|| panic!("the JSON ends early"));
            self.at += 1;
            byte
        }

        fn expect(&mut self, word: &str) {
            for &byte in word.as_bytes() {
                assert_eq!(self.next(), byte, "expected {word:?} at {}", self.at);
            }
        }

        fn value(&mut self) -> Json {
            self.space();
            match self.bytes.get(self.at) {
                Some(b'n') => {
                    self.expect("null");
                    Json::Null
                }
                Some(b't') => {
                    self.expect("true");
                    Json::Bool(true)
                }
                Some(b'f') => {
                    self.expect("false");
                    Json::Bool(false)
                }
                Some(b'"') => Json::Text(self.string()),
                Some(b'[') => {
                    self.at += 1;
                    let mut items = Vec::new();
                    self.space();
                    if self.bytes.get(self.at) == Some(&b']') {
                        self.at += 1;
                        return Json::List(items);
                    }
                    loop {
                        items.push(self.value());
                        self.space();
                        match self.next() {
                            b',' => continue,
                            b']' => return Json::List(items),
                            other => panic!("unexpected {:?} in a list", other as char),
                        }
                    }
                }
                Some(b'{') => {
                    self.at += 1;
                    let mut members = Vec::new();
                    self.space();
                    if self.bytes.get(self.at) == Some(&b'}') {
                        self.at += 1;
                        return Json::Object(members);
                    }
                    loop {
                        self.space();
                        let key = self.string();
                        self.space();
                        self.expect(":");
                        members.push((key, self.value()));
                        self.space();
                        match self.next() {
                            b',' => continue,
                            b'}' => return Json::Object(members),
                            other => panic!("unexpected {:?} in an object", other as char),
                        }
                    }
                }
                _ => self.number(),
            }
        }

        fn number(&mut self) -> Json {
            let start = self.at;
            while matches!(
                self.bytes.get(self.at),
                Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
            ) {
                self.at += 1;
            }
            let text = std::str::from_utf8(&self.bytes[start..self.at]).expect("ASCII number");
            Json::Number(
                text.parse()
                    .unwrap_or_else(|error| panic!("number {text:?} at {start}: {error}")),
            )
        }

        fn hex4(&mut self) -> u32 {
            let mut value = 0;
            for _ in 0..4 {
                let digit = (self.next() as char)
                    .to_digit(16)
                    .unwrap_or_else(|| panic!("a hexadecimal digit at {}", self.at));
                value = value * 16 + digit;
            }
            value
        }

        fn string(&mut self) -> String {
            self.expect("\"");
            let mut out = Vec::new();
            loop {
                match self.next() {
                    b'"' => break,
                    b'\\' => {
                        let escaped = match self.next() {
                            b'"' => '"',
                            b'\\' => '\\',
                            b'/' => '/',
                            b'b' => '\u{8}',
                            b'f' => '\u{c}',
                            b'n' => '\n',
                            b'r' => '\r',
                            b't' => '\t',
                            b'u' => {
                                let high = self.hex4();
                                let scalar = if (0xD800..0xDC00).contains(&high) {
                                    self.expect("\\u");
                                    let low = self.hex4();
                                    assert!((0xDC00..0xE000).contains(&low), "a low surrogate");
                                    0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
                                } else {
                                    high
                                };
                                char::from_u32(scalar)
                                    .unwrap_or_else(|| panic!("U+{scalar:X} is no scalar"))
                            }
                            other => panic!("unknown escape \\{}", other as char),
                        };
                        let mut buffer = [0; 4];
                        out.extend_from_slice(escaped.encode_utf8(&mut buffer).as_bytes());
                    }
                    byte => out.push(byte),
                }
            }
            String::from_utf8(out).expect("UTF-8 text")
        }
    }

    /// The Chrome 147 Windows recording of generic families.
    fn recording() -> Json {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/generic-families-windows-v1")
            .join("chromium-windows.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        Reader::parse(&text)
    }

    /// The `results` rows of one `family` (`None` for no `font-family`), as
    /// (sample, fonts, width) in recording order.
    fn rows<'a>(recording: &'a Json, family: Option<&str>) -> Vec<(&'a str, &'a Json, &'a Json)> {
        recording
            .get("results")
            .list()
            .iter()
            .filter(|row| row.get("family").text() == family)
            .map(|row| {
                let sample = row.get("sample").text().expect("a sample name");
                (sample, row.get("fonts"), row.get("width"))
            })
            .collect()
    }

    /// Each generic keyword of the recording gets the family Chrome used for
    /// its Latin row; a keyword whose every row is the same as the row with no
    /// `font-family` is one Chrome leaves unresolved, and gets `None`.
    #[test]
    fn every_recorded_generic_matches_the_table() {
        let recording = recording();
        assert_eq!(recording.get("chromium").text(), Some("147.0.7727.50"));
        assert_eq!(recording.get("platform").text(), Some("windows"));
        let default = rows(&recording, None);
        assert_eq!(default.len(), 16, "sixteen samples without a family");

        let mut recorded: Vec<&str> = recording
            .get("results")
            .list()
            .iter()
            .filter_map(|row| row.get("family").text())
            .collect();
        recorded.dedup();
        assert_eq!(recorded, KEYWORDS, "the recording covers every keyword");

        for keyword in KEYWORDS {
            let own = rows(&recording, Some(keyword));
            assert_eq!(own.len(), 16, "{keyword}: sixteen samples");
            let unresolved = own == default;
            let expected = if unresolved {
                None
            } else {
                let (_, fonts, _) = own
                    .iter()
                    .find(|(sample, _, _)| *sample == "latin")
                    .unwrap_or_else(|| panic!("{keyword} has a Latin row"));
                let [font] = fonts.list() else {
                    panic!("{keyword}: one font for the Latin text, not {fonts:?}");
                };
                assert_eq!(font.get("isCustomFont"), &Json::Bool(false), "{keyword}");
                font.get("familyName").text()
            };
            assert_eq!(family_for_generic(keyword), expected, "{keyword}");
        }
    }

    /// The `sizes` rows: `monospace` gets Chrome's 13px monospace size and
    /// `ui-monospace` keeps the 16px default, so `ui-monospace` is not mapped
    /// to the `monospace` family.
    #[test]
    fn ui_monospace_is_not_monospace() {
        let recording = recording();
        let size = |id: &str| {
            recording
                .get("sizes")
                .list()
                .iter()
                .find(|row| row.get("id").text() == Some(id))
                .unwrap_or_else(|| panic!("a sizes row {id:?}"))
                .get("font_size")
                .text()
                .expect("a computed size")
                .to_owned()
        };
        assert_eq!(size("div"), "16px");
        assert_eq!(size("monospace"), "13px");
        assert_eq!(size("ui-monospace"), "16px");
        assert_eq!(family_for_generic("monospace"), Some("Consolas"));
        assert_eq!(family_for_generic("ui-monospace"), None);
    }

    /// CSS Fonts 4, §2.1.5: `serif`, `sans-serif` and `monospace` always map
    /// to a font; the `ui-` families need not.
    #[test]
    fn the_required_generics_map_to_a_family() {
        for keyword in ["serif", "sans-serif", "monospace"] {
            assert!(family_for_generic(keyword).is_some(), "{keyword}");
        }
        for keyword in ["ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded"] {
            assert_eq!(family_for_generic(keyword), None, "{keyword}");
        }
    }

    /// Names other than the keywords the caller writes are no generics:
    /// installed family names, other cases (a quoted family name, §2.1.1),
    /// spaces, the `generic()` function of §2.1.2, non-ASCII text.
    #[test]
    fn other_names_are_not_generics() {
        for name in [
            "",
            "Serif",
            "SANS-SERIF",
            "Monospace",
            " serif",
            "serif ",
            "serif,",
            "sans",
            "sans-serif-x",
            "generic(fangsong)",
            "FangSong",
            "Times New Roman",
            "Arial",
            "Consolas",
            "Segoe UI",
            "sérif",
            "ſerif",
            "微軟正黑體",
            "\u{0}",
        ] {
            assert_eq!(family_for_generic(name), None, "{name:?}");
        }
    }

    /// The table has each keyword once, and an answer is an installed family
    /// name, never a keyword the caller would have to look up again.
    #[test]
    fn the_table_is_one_entry_per_keyword_and_answers_are_families() {
        let keywords: Vec<&str> = GENERIC_FAMILIES
            .iter()
            .map(|(keyword, _)| *keyword)
            .collect();
        assert_eq!(keywords, KEYWORDS);
        for (keyword, family) in GENERIC_FAMILIES {
            if let Some(family) = family {
                assert!(!family.is_empty(), "{keyword}");
                assert_eq!(family_for_generic(family), None, "{keyword} -> {family}");
            }
        }
    }
}

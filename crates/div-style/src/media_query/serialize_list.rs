//! Serializing a whole media query list.
//!
//! CSSOM, §4.2 (serializing media queries), "serialize a media query list":
//! an empty list serializes as the empty string; otherwise each query is
//! serialized in list order and the results form a comma-separated list,
//! which CSSOM, §2.1 (common serializing idioms) joins with a comma and one
//! space, with nothing before the first item or after the last.
//!
//! The parser has already applied Media Queries 5, §2.1 (combining media
//! queries) and §3.2 (error handling): the list is split at top-level
//! commas and an invalid query, an empty entry between commas included,
//! is already `not all`. So this file only joins what the parser kept.
//!
//! Pinned Chromium 147 agrees on every list in both oracles:
//! `tests/fidelity/fixtures/match-media-v1/chromium-windows.json`
//! (`matchMedia(text).media`) and
//! `tests/fidelity/fixtures/media-list-text-v1/chromium-linux.json`
//! (`matchMedia(text).media` and a `<style media>` sheet's `MediaList`).

use super::MediaQuery;

/// Writes the serialization of a media query list, as CSSOM, §4.2
/// (serializing media queries) defines it, to `out`.
///
/// An empty list writes nothing, so its text is the empty string, as
/// Chromium 147 reports for `matchMedia("")` and whitespace-only text.
/// Otherwise each query is written with its own `Display`, in order, with
/// `", "` between consecutive queries (CSSOM, §2.1, "serialize a
/// comma-separated list"); Chromium 147 reports `"screen , print"` and
/// `"screen,print"` both as `"screen, print"`. An error from `out` stops the
/// writing and is returned.
pub(super) fn write_query_list(
    out: &mut dyn std::fmt::Write,
    queries: &[MediaQuery],
) -> std::fmt::Result {
    let mut separator = "";
    for query in queries {
        out.write_str(separator)?;
        out.write_fmt(format_args!("{query}"))?;
        separator = ", ";
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Unit tests from CSSOM, §4.2 and §2.1, and from the two Chromium 147
    //! oracles. The oracles are read at run time from the repository's
    //! `tests/fidelity/fixtures`, with a small JSON reader below because
    //! this crate has no JSON dependency.

    use super::super::{parse_media_query_list, MediaQuery, MediaRestrictor, MediaType};
    use super::write_query_list;
    use std::path::PathBuf;

    fn query(restrictor: MediaRestrictor, media_type: MediaType) -> MediaQuery {
        MediaQuery {
            restrictor,
            media_type,
            condition: None,
        }
    }

    fn text_of(queries: &[MediaQuery]) -> String {
        let mut text = String::new();
        write_query_list(&mut text, queries).expect("a String accepts all text");
        text
    }

    /// The text `matchMedia(text).media` reports, through the parser and
    /// this function.
    fn serialized(text: &str) -> String {
        text_of(&parse_media_query_list(text).list.queries)
    }

    // ── CSSOM, §4.2 and §2.1 ────────────────────────────────────────────

    /// CSSOM, §4.2: an empty media query list serializes as the empty
    /// string.
    #[test]
    fn an_empty_list_is_the_empty_string() {
        assert_eq!(text_of(&[]), "");
    }

    /// One query is written alone, with no separator before or after it.
    #[test]
    fn a_single_query_has_no_separator() {
        assert_eq!(
            text_of(&[query(MediaRestrictor::Only, MediaType::Screen)]),
            "only screen"
        );
        assert_eq!(text_of(&[MediaQuery::not_all()]), "not all");
    }

    /// CSSOM, §2.1: items in list order, separated by a comma and one
    /// space, with nothing before the first or after the last.
    #[test]
    fn queries_are_joined_in_order_by_a_comma_and_a_space() {
        let queries = [
            query(MediaRestrictor::None, MediaType::Screen),
            query(MediaRestrictor::Not, MediaType::Print),
            MediaQuery::not_all(),
            query(MediaRestrictor::None, MediaType::Other("tv".to_owned())),
        ];
        assert_eq!(text_of(&queries), "screen, not print, not all, tv");
        assert_eq!(text_of(&queries[..2]), "screen, not print");
    }

    /// The list goes after whatever `out` already holds; nothing is
    /// cleared or added around it.
    #[test]
    fn writes_after_existing_text() {
        let mut text = String::from("@media ");
        let queries = [
            query(MediaRestrictor::None, MediaType::All),
            query(MediaRestrictor::None, MediaType::Print),
        ];
        write_query_list(&mut text, &queries).unwrap();
        assert_eq!(text, "@media all, print");
        let mut empty = String::from("x");
        write_query_list(&mut empty, &[]).unwrap();
        assert_eq!(empty, "x");
    }

    /// `MediaQueryListData`'s `Display` goes through this function.
    #[test]
    fn display_of_the_list_data_uses_it() {
        let list = parse_media_query_list("screen ,print").list;
        assert_eq!(list.to_string(), "screen, print");
        assert_eq!(format!("[{list}]"), "[screen, print]");
    }

    /// A writer that takes at most `budget` bytes and fails after that.
    struct Limited {
        text: String,
        budget: usize,
    }

    impl std::fmt::Write for Limited {
        fn write_str(&mut self, piece: &str) -> std::fmt::Result {
            if piece.len() > self.budget {
                return Err(std::fmt::Error);
            }
            self.budget -= piece.len();
            self.text.push_str(piece);
            Ok(())
        }
    }

    /// An error from `out` is returned, wherever in the list it happens,
    /// and nothing is written after it.
    #[test]
    fn errors_from_out_are_returned() {
        let queries = [
            query(MediaRestrictor::None, MediaType::Screen),
            query(MediaRestrictor::Only, MediaType::Print),
            MediaQuery::not_all(),
        ];
        let full = "screen, only print, not all";
        for budget in 0..full.len() {
            let mut out = Limited {
                text: String::new(),
                budget,
            };
            assert_eq!(
                write_query_list(&mut out, &queries),
                Err(std::fmt::Error),
                "budget {budget}"
            );
            assert!(full.starts_with(&out.text), "budget {budget}");
        }
        let mut out = Limited {
            text: String::new(),
            budget: full.len(),
        };
        assert_eq!(write_query_list(&mut out, &queries), Ok(()));
        assert_eq!(out.text, full);
        let mut nothing = Limited {
            text: String::new(),
            budget: 0,
        };
        assert_eq!(write_query_list(&mut nothing, &[]), Ok(()));
    }

    // ── Chromium 147 oracles ────────────────────────────────────────────

    /// Hand-written list cases from both oracles, so a failure names the
    /// text. Each is `(text, Chromium's matchMedia(text).media)`.
    #[test]
    fn chromium_list_texts() {
        let cases = [
            ("", ""),
            (" ", ""),
            ("\t\n", ""),
            ("screen, print", "screen, print"),
            ("screen,print", "screen, print"),
            ("screen , print", "screen, print"),
            (" screen , print ", "screen, print"),
            ("screen,,print", "screen, not all, print"),
            ("screen, , print", "screen, not all, print"),
            (",", "not all, not all"),
            (", screen", "not all, screen"),
            ("screen,", "screen, not all"),
            ("screen,,", "screen, not all, not all"),
            ("garbage!, print", "not all, print"),
            ("not, screen", "not all, screen"),
            (
                "(width < 400px) , (width > 600px)",
                "(width < 400px), (width > 600px)",
            ),
        ];
        for (text, media) in cases {
            assert_eq!(serialized(text), media, "text {text:?}");
        }
    }

    fn fixture(path: &str) -> Json {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(path);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        Json::parse(&text)
    }

    /// A text whose list form matters: it has a comma, or it is empty or
    /// only white space.
    fn is_list_case(text: &str) -> bool {
        text.contains(',') || text.trim().is_empty()
    }

    /// match-media-v1: every list case's `matchMedia(text).media`.
    #[test]
    fn match_media_oracle_list_cases() {
        let oracle = fixture("match-media-v1/chromium-windows.json");
        assert_eq!(oracle.get("chromium").str(), "147.0.7727.50");
        let mut compared = 0;
        let mut differences = Vec::new();
        for case in oracle.get("queries").array() {
            let text = case.get("query").str();
            if !is_list_case(text) {
                continue;
            }
            compared += 1;
            let expected = case.get("media").str();
            let actual = serialized(text);
            if actual != expected {
                differences.push(format!("{text:?}: {actual:?}, Chromium {expected:?}"));
            }
        }
        assert!(compared >= 12, "only {compared} list cases");
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }

    /// media-list-text-v1: Chromium's `matchMedia(text).media` and the
    /// `<style media>` sheet's `MediaList.mediaText` agree on all 149 texts,
    /// and `mediaText` is the items joined by `", "`, so this function
    /// serves both. The `@media` rule's text differs only for `{screen}`,
    /// where the `{` starts the rule's block, so the rule has an empty
    /// prelude and an empty list; that is the style sheet parser's, not
    /// this serializer's, so these tests hold to `matchMedia` and the
    /// sheet.
    #[test]
    fn media_list_text_oracle_list_cases() {
        let oracle = fixture("media-list-text-v1/chromium-linux.json");
        assert_eq!(oracle.get("chromium").str(), "147.0.7727.50");
        let results = oracle.get("results").array();
        assert_eq!(results.len(), 149);
        let mut compared = 0;
        let mut differences = Vec::new();
        for case in results {
            let text = case.get("text").str();
            let media = case.get("match_media").get("media").str();
            let sheet = case.get("sheet");
            let items: Vec<&str> = sheet.get("items").array().iter().map(Json::str).collect();
            assert_eq!(sheet.get("mediaText").str(), media, "text {text:?}");
            assert_eq!(items.join(", "), media, "text {text:?}");
            if let Json::Object(_) = case.get("rule") {
                let rule = case.get("rule").get("mediaText").str();
                assert!(rule == media || text == "{screen}", "text {text:?}");
            }
            if !is_list_case(text) && items.len() == 1 {
                continue;
            }
            compared += 1;
            let queries = parse_media_query_list(text).list.queries;
            let actual = text_of(&queries);
            let each: Vec<String> = queries.iter().map(ToString::to_string).collect();
            if actual != media || each != items {
                differences.push(format!(
                    "{text:?}: {actual:?} {each:?}, Chromium {media:?} {items:?}"
                ));
            }
        }
        assert!(compared >= 20, "only {compared} list cases");
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }

    /// `screen\,print` is one query whose media type is the identifier
    /// `screen,print`; Chromium 147 keeps it as one item, so a comma in the
    /// text of a query is not a list separator.
    #[test]
    fn an_escaped_comma_is_not_a_separator() {
        let queries = parse_media_query_list("screen\\,print").list.queries;
        assert_eq!(queries.len(), 1);
        assert_eq!(text_of(&queries), "screen,print");
        let queries = parse_media_query_list("func( x , y )").list.queries;
        assert_eq!(queries.len(), 1);
        assert_eq!(text_of(&queries), "func( x , y )");
    }

    // ── A small JSON reader for the oracles ─────────────────────────────

    #[derive(Debug, PartialEq)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn parse(text: &str) -> Json {
            let mut reader = Reader {
                chars: text.chars().collect(),
                at: 0,
            };
            let value = reader.value();
            reader.skip_space();
            assert_eq!(reader.at, reader.chars.len(), "trailing text in JSON");
            value
        }

        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no member {key:?}")),
                other => panic!("{other:?} is not an object"),
            }
        }

        fn str(&self) -> &str {
            match self {
                Json::String(text) => text,
                other => panic!("{other:?} is not a string"),
            }
        }

        fn array(&self) -> &[Json] {
            match self {
                Json::Array(items) => items,
                other => panic!("{other:?} is not an array"),
            }
        }
    }

    struct Reader {
        chars: Vec<char>,
        at: usize,
    }

    impl Reader {
        fn peek(&self) -> char {
            *self.chars.get(self.at).expect("JSON ends early")
        }

        fn bump(&mut self) -> char {
            let c = self.peek();
            self.at += 1;
            c
        }

        fn expect(&mut self, wanted: char) {
            let c = self.bump();
            assert_eq!(c, wanted, "JSON at {}", self.at);
        }

        fn skip_space(&mut self) {
            while self
                .chars
                .get(self.at)
                .is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
            {
                self.at += 1;
            }
        }

        fn word(&mut self, word: &str, value: Json) -> Json {
            for wanted in word.chars() {
                self.expect(wanted);
            }
            value
        }

        fn value(&mut self) -> Json {
            self.skip_space();
            match self.peek() {
                '{' => self.object(),
                '[' => self.array(),
                '"' => Json::String(self.string()),
                't' => self.word("true", Json::Bool(true)),
                'f' => self.word("false", Json::Bool(false)),
                'n' => self.word("null", Json::Null),
                _ => self.number(),
            }
        }

        fn object(&mut self) -> Json {
            self.expect('{');
            let mut members = Vec::new();
            self.skip_space();
            if self.peek() == '}' {
                self.at += 1;
                return Json::Object(members);
            }
            loop {
                self.skip_space();
                let name = self.string();
                self.skip_space();
                self.expect(':');
                members.push((name, self.value()));
                self.skip_space();
                match self.bump() {
                    ',' => {}
                    '}' => return Json::Object(members),
                    other => panic!("unexpected {other:?} in JSON object"),
                }
            }
        }

        fn array(&mut self) -> Json {
            self.expect('[');
            let mut items = Vec::new();
            self.skip_space();
            if self.peek() == ']' {
                self.at += 1;
                return Json::Array(items);
            }
            loop {
                items.push(self.value());
                self.skip_space();
                match self.bump() {
                    ',' => {}
                    ']' => return Json::Array(items),
                    other => panic!("unexpected {other:?} in JSON array"),
                }
            }
        }

        fn hex4(&mut self) -> u32 {
            let mut code = 0;
            for _ in 0..4 {
                let digit = self.bump().to_digit(16).expect("hex digit in JSON escape");
                code = code * 16 + digit;
            }
            code
        }

        fn string(&mut self) -> String {
            self.expect('"');
            let mut text = String::new();
            loop {
                match self.bump() {
                    '"' => return text,
                    '\\' => match self.bump() {
                        '"' => text.push('"'),
                        '\\' => text.push('\\'),
                        '/' => text.push('/'),
                        'b' => text.push('\u{8}'),
                        'f' => text.push('\u{c}'),
                        'n' => text.push('\n'),
                        'r' => text.push('\r'),
                        't' => text.push('\t'),
                        'u' => {
                            let mut code = self.hex4();
                            if (0xD800..0xDC00).contains(&code) {
                                self.expect('\\');
                                self.expect('u');
                                let low = self.hex4();
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            }
                            text.push(char::from_u32(code).expect("JSON escape is a scalar"));
                        }
                        other => panic!("unknown JSON escape {other:?}"),
                    },
                    c => text.push(c),
                }
            }
        }

        fn number(&mut self) -> Json {
            let start = self.at;
            while self
                .chars
                .get(self.at)
                .is_some_and(|c| matches!(c, '-' | '+' | '.' | 'e' | 'E' | '0'..='9'))
            {
                self.at += 1;
            }
            let lexeme: String = self.chars[start..self.at].iter().collect();
            Json::Number(lexeme.parse().expect("JSON number"))
        }
    }

    /// The reader itself, on the shapes the oracles use.
    #[test]
    fn json_reader_reads_the_oracle_shapes() {
        let value = Json::parse(
            r#" {"a": [1, -2.5e1, true, false, null], "b": "x\"\\\/\n\u00e9\ud83d\ude00", "c": {}} "#,
        );
        assert_eq!(
            value.get("a"),
            &Json::Array(vec![
                Json::Number(1.0),
                Json::Number(-25.0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null,
            ])
        );
        assert_eq!(value.get("b").str(), "x\"\\/\n\u{e9}\u{1f600}");
        assert_eq!(value.get("c"), &Json::Object(Vec::new()));
    }
}

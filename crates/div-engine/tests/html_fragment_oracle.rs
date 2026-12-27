//! The HTML parser of a paste against pinned Chromium 147: the `innerHTML` of
//! a `body` given each string, in
//! `tests/fidelity/fixtures/rich-clipboard-v1/parse-linux.json`, which
//! `tools/qualification/capture_rich_clipboard_oracle.py` records.

use div_engine::{html_of, parse_html};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/rich-clipboard-v1/parse-linux.json");

/// What the parser leaves out, and what it gives instead.
const DIFFERENT: [(&str, &str); 1] = [
    // Only the common named character references are known.
    (
        "&amp;&lt;&gt;&quot;&apos;&nbsp;&copy;&copy &notit; &notin; &hellip;&mdash;&#8217;&#x41;&#128;&#0;",
        "&amp;&lt;&gt;\"'&nbsp;\u{a9}\u{a9} \u{ac}it; \u{ac}in; \u{2026}\u{2014}\u{2019}A\u{20ac}\u{fffd}",
    ),
];

/// The parser gives no comments.
fn without_comments(html: &str) -> String {
    let mut kept = String::new();
    let mut rest = html;
    while let Some((before, after)) = rest.split_once("<!--") {
        kept.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, rest)| rest);
    }
    kept + rest
}

#[test]
fn a_fragment_parses_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut wrong = Vec::new();
    for case in oracle["cases"].as_array().unwrap() {
        let html = case[0].as_str().unwrap();
        let known = DIFFERENT.iter().find(|(name, _)| *name == html);
        let expected = known.map_or_else(
            || without_comments(case[1].as_str().unwrap()),
            |(_, ours)| (*ours).to_owned(),
        );
        let parsed = html_of(&parse_html(html));
        if parsed != expected {
            wrong.push(format!(
                "{html:?}\n  gives {parsed:?}\n  not   {expected:?}"
            ));
        }
        if known.is_some_and(|(_, ours)| case[1] == *ours) {
            wrong.push(format!("{html:?} is no longer different"));
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

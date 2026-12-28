//! Whether an attribute's value satisfies an attribute selector.
//!
//! Selectors Level 4, section 6.1 (presence and value selectors) and 6.2
//! (substring matching) define the operators; section 6.3 the `i` flag. HTML,
//! section 4.16.2 "Case-sensitivity of selectors", names the attributes whose
//! values HTML documents compare ASCII case-insensitively; the caller folds
//! that list and the flag into one `case_insensitive` argument. HTML's
//! "space-separated tokens" (common microsyntaxes) say which characters part
//! the words that `~=` looks at: ASCII whitespace.
//!
//! What pinned Chrome 147 matches for every operator, test value and flag is
//! recorded in `tests/fidelity/fixtures/attribute-selectors-v1`, which the
//! tests below replay.

use div_style::selector::AttributeMatcher;

use super::is_html_space;

/// Whether an attribute whose value is `value` satisfies `matcher`.
///
/// The caller has already found the attribute by name, so
/// [`AttributeMatcher::Present`] holds for any value. With
/// `case_insensitive`, values are compared ASCII case-insensitively: only the
/// letters A to Z and a to z are folded (Selectors 4, section 6.3), so `K`
/// does not match the Kelvin sign and `ä` does not match `Ä`. Otherwise
/// values are compared code point for code point.
///
/// Every comparison walks the value once, so the time is linear in the
/// lengths of the value and the selector's value.
pub(super) fn attribute_value_matches(
    matcher: &AttributeMatcher,
    value: &str,
    case_insensitive: bool,
) -> bool {
    let fold = Fold(case_insensitive);
    match matcher {
        // Selectors 4, section 6.1: `[att]` asks only whether it is there.
        AttributeMatcher::Present => true,
        // Section 6.1: `[att=val]`, the value is exactly `val`.
        AttributeMatcher::Exact(wanted) => fold.same(value, wanted),
        // Section 6.1: `[att~=val]`, one of the value's white-space-separated
        // words is exactly `val`. A `val` that is empty or holds white space
        // can never be such a word, so it represents nothing.
        AttributeMatcher::Includes(wanted) => {
            !wanted.is_empty()
                && !wanted.contains(is_html_space)
                && value
                    .split(is_html_space)
                    .any(|word| fold.same(word, wanted))
        }
        // Section 6.1: `[att|=val]`, the value is exactly `val` or begins
        // with `val` immediately followed by `-`. An empty `val` therefore
        // matches an empty value and one that begins with `-`.
        AttributeMatcher::DashMatch(wanted) => {
            fold.same(value, wanted)
                || (value.as_bytes().get(wanted.len()) == Some(&b'-')
                    && fold.starts_with(value, wanted))
        }
        // Section 6.2: `^=`, `$=` and `*=` with an empty value represent
        // nothing.
        AttributeMatcher::Prefix(wanted) => !wanted.is_empty() && fold.starts_with(value, wanted),
        AttributeMatcher::Suffix(wanted) => !wanted.is_empty() && fold.ends_with(value, wanted),
        AttributeMatcher::Substring(wanted) => !wanted.is_empty() && fold.contains(value, wanted),
    }
}

/// A comparison that folds ASCII case or not.
///
/// The comparisons work on bytes. ASCII case folding maps an ASCII byte only
/// to an ASCII byte and leaves every other byte alone, so two UTF-8 strings
/// that compare equal byte for byte under it compare equal code point for
/// code point, and a match always ends on a character boundary. Nothing here
/// slices a `str`, so no input can split a character.
#[derive(Clone, Copy)]
struct Fold(bool);

impl Fold {
    fn same_bytes(self, left: &[u8], right: &[u8]) -> bool {
        if self.0 {
            left.eq_ignore_ascii_case(right)
        } else {
            left == right
        }
    }

    fn same(self, left: &str, right: &str) -> bool {
        self.same_bytes(left.as_bytes(), right.as_bytes())
    }

    fn starts_with(self, value: &str, prefix: &str) -> bool {
        value
            .as_bytes()
            .get(..prefix.len())
            .is_some_and(|head| self.same_bytes(head, prefix.as_bytes()))
    }

    fn ends_with(self, value: &str, suffix: &str) -> bool {
        let value = value.as_bytes();
        value.len() >= suffix.len()
            && self.same_bytes(&value[value.len() - suffix.len()..], suffix.as_bytes())
    }

    /// `str::contains` searches in linear time; folding both sides to ASCII
    /// lower case first keeps that, at the cost of two copies.
    fn contains(self, value: &str, part: &str) -> bool {
        if self.0 {
            value
                .to_ascii_lowercase()
                .contains(part.to_ascii_lowercase().as_str())
        } else {
            value.contains(part)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::attribute_value_matches;
    use div_style::selector::{AttributeMatcher, SimpleSelector};
    use div_style::selector_parser::parse_selector_list;
    use serde_json::Value;

    fn all_matchers(wanted: &str) -> [AttributeMatcher; 6] {
        let wanted = wanted.to_owned();
        [
            AttributeMatcher::Exact(wanted.clone()),
            AttributeMatcher::Includes(wanted.clone()),
            AttributeMatcher::DashMatch(wanted.clone()),
            AttributeMatcher::Prefix(wanted.clone()),
            AttributeMatcher::Suffix(wanted.clone()),
            AttributeMatcher::Substring(wanted),
        ]
    }

    /// A probe element of the oracle's markup: whether it is an HTML element,
    /// its local name and its attributes as the HTML parser leaves them
    /// (attribute names of HTML elements in lower case, character
    /// references decoded).
    struct Probe {
        id: &'static str,
        html: bool,
        local: &'static str,
        attributes: Vec<(&'static str, &'static str)>,
    }

    /// The probes of `markup` in the attribute-selectors-v1 oracle, in
    /// document order. `upname` is written `A="v"`; the HTML parser lowers
    /// the name. The `svg` element keeps `viewBox` as written.
    fn probes() -> Vec<Probe> {
        let div = |id: &'static str, attributes: &[(&'static str, &'static str)]| {
            let mut all = vec![("id", id)];
            all.extend_from_slice(attributes);
            Probe {
                id,
                html: true,
                local: "div",
                attributes: all,
            }
        };
        let mut probes = vec![
            div("v", &[("a", "v")]),
            div("V", &[("a", "V")]),
            div("empty", &[("a", "")]),
            div("bare", &[("a", "")]),
            div("list", &[("a", "x v y")]),
            div("listtab", &[("a", "x\tv\ny")]),
            div("pad", &[("a", "  v  ")]),
            div("hy", &[("a", "v-x")]),
            div("HY", &[("a", "V-x")]),
            div("hyonly", &[("a", "v-")]),
            div("vx", &[("a", "vx")]),
            div("xv", &[("a", "xv")]),
            div("xvx", &[("a", "xvx")]),
            div("auml", &[("a", "\u{e4}")]),
            div("Auml", &[("a", "\u{c4}")]),
            div("eacute", &[("a", "\u{e9}-x")]),
            div("kelvin", &[("a", "\u{212a}")]),
            div("k", &[("a", "k")]),
            div("sharp", &[("a", "\u{df}")]),
            div("dotI", &[("a", "\u{130}")]),
            div("upname", &[("a", "v")]),
            div("none", &[]),
        ];
        for (id, value) in [("itext", "TEXT"), ("ilow", "text")] {
            probes.push(Probe {
                id,
                html: true,
                local: "input",
                attributes: vec![("id", id), ("type", value)],
            });
        }
        probes.extend([
            div("dtype", &[("type", "TEXT")]),
            div("len", &[("lang", "EN-us")]),
            div("lenlow", &[("lang", "en")]),
            div("drtl", &[("dir", "RTL")]),
            div("dtitle", &[("title", "Hello")]),
            div("ddata", &[("data-x", "Hello")]),
        ]);
        probes.push(Probe {
            id: "svg",
            html: false,
            local: "svg",
            attributes: vec![
                ("id", "svg"),
                ("type", "TEXT"),
                ("viewBox", "0 0 1 1"),
                ("a", "V"),
            ],
        });
        probes
    }

    fn oracle() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/attribute-selectors-v1/chromium-linux.json");
        let text = std::fs::read_to_string(&path).expect("the attribute selector oracle");
        serde_json::from_str(&text).expect("the oracle is JSON")
    }

    /// Replays every selector of attribute-selectors-v1 that Chrome accepted
    /// and that is one compound of type and attribute selectors.
    ///
    /// The oracle asks a whole document; this function sees one attribute.
    /// Each probe is mapped as `selector_match.rs` maps an element: the
    /// first attribute whose name the selector names (`name_matches`, exact
    /// on HTML elements, ASCII case-insensitive on the SVG one) gives
    /// `value`, and `case_insensitive` is the `i` flag or the caller's list
    /// of HTML's case-insensitive attributes. A probe without the attribute
    /// matches nothing. Selectors that Chrome rejected, and the case rule of
    /// attribute names, belong to the parser and the caller.
    #[test]
    fn values_match_as_in_chromium() {
        let oracle = oracle();
        let probes = probes();
        let ids: Vec<&str> = oracle["probes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap())
            .collect();
        let ours: Vec<&str> = probes.iter().map(|probe| probe.id).collect();
        assert_eq!(ids, ours, "the probe table follows the oracle's markup");
        let markup = oracle["markup"].as_str().unwrap();
        for probe in &probes {
            let written = [' ', '>'].map(|end| format!("id={}{end}", probe.id));
            assert!(
                written.iter().any(|text| markup.contains(text.as_str())),
                "{}",
                probe.id
            );
        }

        let (mut replayed, mut failures) = (0, Vec::new());
        for result in oracle["results"].as_array().unwrap() {
            if result.get("throws").is_some() {
                continue;
            }
            let text = result["selector"].as_str().unwrap();
            let Ok(list) = parse_selector_list(text, None) else {
                continue;
            };
            let [selector] = list.as_slice() else {
                continue;
            };
            let simple = &selector.subject.simple;
            let usable = selector.ancestors.is_empty()
                && selector.pseudo_element.is_none()
                && simple.iter().all(|simple| {
                    matches!(
                        simple,
                        SimpleSelector::Universal
                            | SimpleSelector::Tag(_)
                            | SimpleSelector::Attribute(_)
                    )
                })
                && simple
                    .iter()
                    .any(|simple| matches!(simple, SimpleSelector::Attribute(_)));
            if !usable {
                continue;
            }
            let expected: Vec<&str> = result["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect();
            let actual: Vec<&str> = probes
                .iter()
                .filter(|probe| {
                    simple.iter().all(|simple| match simple {
                        SimpleSelector::Tag(name) => {
                            super::super::name_matches(probe.html, name, probe.local)
                        }
                        SimpleSelector::Attribute(attribute) => probe
                            .attributes
                            .iter()
                            .find(|(name, _)| {
                                super::super::name_matches(probe.html, &attribute.name, name)
                            })
                            .is_some_and(|(_, value)| {
                                let insensitive = attribute.case_insensitive
                                    || super::super::is_legacy_case_insensitive_attribute(
                                        &attribute.name,
                                    );
                                attribute_value_matches(&attribute.matcher, value, insensitive)
                            }),
                        _ => true,
                    })
                })
                .map(|probe| probe.id)
                .collect();
            replayed += 1;
            if actual != expected {
                failures.push(format!("{text}: Chromium {expected:?}, ours {actual:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // Chrome accepted 379 of the 607 selectors; all but `[a]:not(...)`
        // are one compound of type and attribute selectors.
        assert!(replayed >= 370, "only {replayed} selectors replayed");
    }

    /// Selectors 4, sections 6.1 and 6.2: an empty selector value.
    #[test]
    fn empty_selector_values() {
        for insensitive in [false, true] {
            for value in ["", "-", "-x", "x", " "] {
                let [exact, includes, dash, prefix, suffix, substring] = all_matchers("");
                assert_eq!(
                    attribute_value_matches(&exact, value, insensitive),
                    value.is_empty()
                );
                assert!(!attribute_value_matches(&includes, value, insensitive));
                // `|=""` is the value "" or one that begins with "-".
                assert_eq!(
                    attribute_value_matches(&dash, value, insensitive),
                    value.is_empty() || value.starts_with('-'),
                    "{value:?}"
                );
                for matcher in [prefix, suffix, substring] {
                    assert!(!attribute_value_matches(&matcher, value, insensitive));
                }
            }
        }
        assert!(attribute_value_matches(
            &AttributeMatcher::Present,
            "",
            false
        ));
    }

    /// HTML, space-separated tokens: the words of `~=` are parted by ASCII
    /// whitespace (space, tab, line feed, form feed, carriage return) and
    /// nothing else.
    #[test]
    fn includes_splits_on_ascii_whitespace_only() {
        let includes = AttributeMatcher::Includes("v".to_owned());
        for separator in [' ', '\t', '\n', '\x0C', '\r'] {
            let value = format!("x{separator}v{separator}{separator}y");
            assert!(
                attribute_value_matches(&includes, &value, false),
                "{value:?}"
            );
        }
        for other in ['\x0B', '\u{a0}', '\u{2003}', '\u{3000}', '-', ','] {
            let value = format!("x{other}v");
            assert!(
                !attribute_value_matches(&includes, &value, false),
                "{value:?}"
            );
        }
        // A word with white space in it is never one of the words.
        for wanted in ["x v", "\tv", "v\n", " "] {
            let matcher = AttributeMatcher::Includes(wanted.to_owned());
            assert!(!attribute_value_matches(&matcher, "x v y", false));
            assert!(!attribute_value_matches(&matcher, wanted, false));
        }
    }

    /// Selectors 4, section 6.3: the `i` flag folds ASCII letters only.
    #[test]
    fn case_folding_is_ascii_only() {
        let exact = |wanted: &str, value: &str, insensitive| {
            attribute_value_matches(
                &AttributeMatcher::Exact(wanted.to_owned()),
                value,
                insensitive,
            )
        };
        assert!(exact("Hello", "hELLO", true));
        assert!(!exact("Hello", "hELLO", false));
        for (left, right) in [
            ("k", "\u{212a}"),
            ("\u{e4}", "\u{c4}"),
            ("i", "\u{130}"),
            ("ss", "\u{df}"),
            ("\u{3c3}", "\u{3a3}"),
        ] {
            assert!(!exact(left, right, true), "{left} {right}");
        }
    }

    /// A straightforward model of section 6.1 and 6.2 over code points, to
    /// hold the byte-level comparisons to on many short strings. Multibyte
    /// characters sit next to ASCII letters so that a match that ended
    /// inside a character, or a slice across one, would show.
    #[test]
    fn agrees_with_a_code_point_model() {
        fn fold(text: &str, insensitive: bool) -> Vec<char> {
            text.chars()
                .map(|c| {
                    if insensitive {
                        c.to_ascii_lowercase()
                    } else {
                        c
                    }
                })
                .collect()
        }
        fn model(matcher: &AttributeMatcher, value: &str, insensitive: bool) -> bool {
            let value_chars = fold(value, insensitive);
            let words = |wanted: &[char]| {
                value_chars
                    .split(|c| [' ', '\t', '\n', '\x0C', '\r'].contains(c))
                    .any(|word| word == wanted)
            };
            match matcher {
                AttributeMatcher::Present => true,
                AttributeMatcher::Exact(w) => value_chars == fold(w, insensitive),
                AttributeMatcher::Includes(w) => {
                    let w = fold(w, insensitive);
                    !w.is_empty() && words(&w)
                }
                AttributeMatcher::DashMatch(w) => {
                    let w = fold(w, insensitive);
                    value_chars == w
                        || value_chars.len() > w.len()
                            && value_chars[..w.len()] == w[..]
                            && value_chars[w.len()] == '-'
                }
                AttributeMatcher::Prefix(w) => {
                    let w = fold(w, insensitive);
                    !w.is_empty() && value_chars.starts_with(&w)
                }
                AttributeMatcher::Suffix(w) => {
                    let w = fold(w, insensitive);
                    !w.is_empty() && value_chars.ends_with(&w)
                }
                AttributeMatcher::Substring(w) => {
                    let w = fold(w, insensitive);
                    !w.is_empty() && value_chars.windows(w.len()).any(|part| part == &w[..])
                }
            }
        }
        let alphabet = [
            "a",
            "A",
            "\u{e9}",
            "\u{c9}",
            "-",
            " ",
            "\u{20ac}",
            "\u{1f600}",
        ];
        let mut strings = vec![String::new()];
        for length in 1..=3 {
            let mut index = vec![0; length];
            loop {
                strings.push(index.iter().map(|&i| alphabet[i]).collect());
                let mut place = 0;
                while place < length {
                    index[place] += 1;
                    if index[place] < alphabet.len() {
                        break;
                    }
                    index[place] = 0;
                    place += 1;
                }
                if place == length {
                    break;
                }
            }
        }
        let wanted: Vec<&String> = strings.iter().filter(|s| s.chars().count() <= 2).collect();
        for value in &strings {
            for w in &wanted {
                for matcher in all_matchers(w) {
                    for insensitive in [false, true] {
                        assert_eq!(
                            attribute_value_matches(&matcher, value, insensitive),
                            model(&matcher, value, insensitive),
                            "{matcher:?} {value:?} {insensitive}"
                        );
                    }
                }
            }
        }
    }

    /// A selector value longer than the attribute's, or one that would end
    /// inside a multibyte character, neither panics nor matches.
    #[test]
    fn lengths_and_boundaries() {
        for matcher in all_matchers("\u{e9}\u{e9}\u{e9}") {
            assert!(!attribute_value_matches(&matcher, "\u{e9}", true));
            assert!(!attribute_value_matches(&matcher, "", false));
        }
        // An ASCII selector value against a value of one two-byte character.
        for matcher in all_matchers("a") {
            assert!(!attribute_value_matches(&matcher, "\u{e9}", true));
        }
        let dash = AttributeMatcher::DashMatch("\u{e9}".to_owned());
        assert!(attribute_value_matches(&dash, "\u{e9}-x", false));
        assert!(!attribute_value_matches(&dash, "\u{e9}\u{e9}", false));
    }
}

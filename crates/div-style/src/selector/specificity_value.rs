//! The value of a selector's specificity.
//!
//! Selectors Level 4, §15 ("Calculating a selector's specificity") gives a
//! selector three counts, written `(A, B, C)`: its ID selectors; its class
//! selectors, attribute selectors and pseudo-classes; and its type selectors
//! and pseudo-elements. The sibling `specificity` module does the counting;
//! this one holds the result, adds two results together and orders them.
//!
//! Two rules from §15 shape the type:
//!
//! - Order: specificities compare count by count, `A` first. The first
//!   count that differs decides, and three equal counts make equal
//!   specificities. No number of `B` or `C` selectors outweighs one more
//!   `A`.
//! - Limits: an implementation may cap each count, provided a count past the
//!   cap is held at the cap instead of wrapping. Chromium 147 caps each
//!   count at 255. The `selector-specificity-v1` oracle reports 300 classes
//!   as `(0, 255, 0)`, 300 IDs as `(255, 0, 0)` and 300 type selectors as
//!   `(0, 0, 255)`; the `specificity-pairs-v1` oracle has 256 classes tie
//!   with 255, 300 with 299, and 255 to 1000 classes still lose to a single
//!   ID. So each count is a `u8` that saturates on its own and never carries
//!   into its neighbour.

use super::Selector;

/// A selector's specificity: the counts `(A, B, C)` of Selectors 4 §15,
/// each held at 255 at most (the Chromium 147 limit, see the module
/// documentation).
///
/// The derived [`Ord`] compares the fields in the order they are declared,
/// `ids`, then `classes`, then `types`, which is the count-by-count order
/// of §15. [`PartialEq`] and [`Hash`] look at the same three counts, so
/// equal values hash alike. [`Default`] is `(0, 0, 0)`, the lowest value:
/// the specificity of `*` and of an empty selector list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Specificity {
    /// `A`: ID selectors (Selectors 4 §15, §6.7).
    ids: u8,
    /// `B`: class selectors, attribute selectors and pseudo-classes
    /// (Selectors 4 §15, §6, §6.6, §3.5).
    classes: u8,
    /// `C`: type selectors and pseudo-elements (Selectors 4 §15, §5.1,
    /// §3.6).
    types: u8,
}

impl Specificity {
    /// The specificity with `a` ID-like, `b` class-like and `c` type-like
    /// selectors, in the order of Selectors 4 §15. Every `u8` is a valid
    /// count, so `from_counts(a, b, c).tuple()` is `(a, b, c)`.
    pub(super) const fn from_counts(a: u8, b: u8, c: u8) -> Self {
        Self {
            ids: a,
            classes: b,
            types: c,
        }
    }

    /// The specificity of two parts of one selector together: each count
    /// is the sum of the two, held at 255.
    ///
    /// Selectors 4 §15 requires a count past an implementation's limit to
    /// stay at the limit rather than overflow; Chromium 147's limit is 255
    /// for each count separately (`selector-specificity-v1` and
    /// `specificity-pairs-v1`). A count that reaches the limit leaves the
    /// other two as they are. The sum does not depend on the order of the
    /// operands, and adding [`Specificity::default`] changes nothing.
    pub(super) fn saturating_add(self, other: Self) -> Self {
        Self {
            ids: self.ids.saturating_add(other.ids),
            classes: self.classes.saturating_add(other.classes),
            types: self.types.saturating_add(other.types),
        }
    }

    /// The three counts `(A, B, C)` of Selectors 4 §15: IDs; classes,
    /// attributes and pseudo-classes; types and pseudo-elements.
    pub const fn tuple(self) -> (u8, u8, u8) {
        (self.ids, self.classes, self.types)
    }

    /// The largest specificity over every selector in `selectors`, by the
    /// order of Selectors 4 §15, or `(0, 0, 0)` when there is none.
    ///
    /// This value ignores matching: every selector of the list counts,
    /// whether or not it matches a given element. Selectors 4 §15 gives a
    /// list, for one matching process, the specificity of its most specific
    /// selector among those that match; that choice belongs to the caller,
    /// which knows which selectors matched and can take the largest of
    /// their own [`specificity`](super::Selector::specificity) values. Each
    /// selector is counted once, so the time is linear in the selectors'
    /// own structure.
    pub fn maximum(selectors: &[Selector]) -> Self {
        super::specificity::of_list(selectors)
    }
}

#[cfg(test)]
mod tests {
    use super::Specificity;
    use crate::selector::{PseudoElement, Selector, SelectorList};
    use crate::selector_parser::parse_selector_list;
    use std::cmp::Ordering;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    /// Counts that exercise both ends of the range and the limit.
    const EDGES: [u8; 7] = [0, 1, 2, 127, 128, 254, 255];

    fn every_edge_value() -> Vec<Specificity> {
        let mut values = Vec::new();
        for a in EDGES {
            for b in EDGES {
                for c in EDGES {
                    values.push(Specificity::from_counts(a, b, c));
                }
            }
        }
        values
    }

    /// Selectors 4 §15 as written: the first count that differs decides;
    /// with all three equal, so are the specificities.
    fn order_of_section_15(left: (u8, u8, u8), right: (u8, u8, u8)) -> Ordering {
        let pairs = [(left.0, right.0), (left.1, right.1), (left.2, right.2)];
        for (mine, theirs) in pairs {
            if mine > theirs {
                return Ordering::Greater;
            }
            if mine < theirs {
                return Ordering::Less;
            }
        }
        Ordering::Equal
    }

    fn hash_of(value: Specificity) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn counts_come_back_in_the_order_they_went_in() {
        for count in 0..=u8::MAX {
            assert_eq!(Specificity::from_counts(count, 3, 7).tuple(), (count, 3, 7));
            assert_eq!(Specificity::from_counts(5, count, 9).tuple(), (5, count, 9));
            assert_eq!(Specificity::from_counts(2, 4, count).tuple(), (2, 4, count));
        }
        for value in every_edge_value() {
            let (a, b, c) = value.tuple();
            assert_eq!(Specificity::from_counts(a, b, c), value);
        }
        const BUILT: (u8, u8, u8) = Specificity::from_counts(1, 2, 3).tuple();
        assert_eq!(BUILT, (1, 2, 3));
    }

    #[test]
    fn the_default_is_zero_and_the_lowest_value() {
        let zero = Specificity::default();
        assert_eq!(zero.tuple(), (0, 0, 0));
        assert_eq!(zero, Specificity::from_counts(0, 0, 0));
        for value in every_edge_value() {
            assert!(zero <= value, "{:?}", value.tuple());
        }
    }

    // Selectors 4 §15: a count past the limit is held there; Chromium 147's
    // limit is 255 per count (`selector-specificity-v1`).
    #[test]
    fn sums_are_count_by_count_and_held_at_255() {
        let lone = |position: usize, count: u8| {
            let mut counts = [0; 3];
            counts[position] = count;
            Specificity::from_counts(counts[0], counts[1], counts[2])
        };
        for x in 0..=u8::MAX {
            for y in 0..=u8::MAX {
                let sum = (u16::from(x) + u16::from(y)).min(255) as u8;
                for position in 0..3 {
                    let total = lone(position, x).saturating_add(lone(position, y));
                    assert_eq!(total, lone(position, sum), "{x} + {y} at {position}");
                }
            }
        }
    }

    #[test]
    fn a_full_count_never_spills_into_its_neighbours() {
        let one_of_each = Specificity::from_counts(1, 1, 1);
        for (full, expected) in [
            (Specificity::from_counts(255, 0, 0), (255, 1, 1)),
            (Specificity::from_counts(0, 255, 0), (1, 255, 1)),
            (Specificity::from_counts(0, 0, 255), (1, 1, 255)),
            (Specificity::from_counts(255, 255, 255), (255, 255, 255)),
        ] {
            assert_eq!(full.saturating_add(one_of_each).tuple(), expected);
        }
        let mut classes = Specificity::default();
        for _ in 0..1000 {
            classes = classes.saturating_add(Specificity::from_counts(0, 1, 0));
        }
        assert_eq!(classes.tuple(), (0, 255, 0));
    }

    #[test]
    fn addition_ignores_operand_order_and_zero() {
        let values = every_edge_value();
        for &left in &values {
            assert_eq!(left.saturating_add(Specificity::default()), left);
            assert_eq!(Specificity::default().saturating_add(left), left);
            for &right in values.iter().step_by(5) {
                assert_eq!(left.saturating_add(right), right.saturating_add(left));
            }
        }
    }

    // Selectors 4 §15: the order is count by count, `A` first.
    #[test]
    fn values_order_count_by_count() {
        let values = every_edge_value();
        for &left in &values {
            for &right in &values {
                let expected = order_of_section_15(left.tuple(), right.tuple());
                assert_eq!(left.cmp(&right), expected, "{left:?} vs {right:?}");
                assert_eq!(left.partial_cmp(&right), Some(expected));
                assert_eq!(left == right, expected == Ordering::Equal);
                if left == right {
                    assert_eq!(hash_of(left), hash_of(right));
                }
            }
        }
        let from = |(a, b, c)| Specificity::from_counts(a, b, c);
        assert!(from((1, 0, 0)) > from((0, 255, 255)));
        assert!(from((0, 1, 0)) > from((0, 0, 255)));
        assert!(from((0, 0, 1)) > from((0, 0, 0)));
        assert_eq!(from((3, 2, 1)).max(from((3, 1, 9))), from((3, 2, 1)));
    }

    #[test]
    fn values_differing_in_any_count_are_unequal() {
        let base = Specificity::from_counts(4, 5, 6);
        for other in [(3, 5, 6), (4, 4, 6), (4, 5, 7)] {
            let other = Specificity::from_counts(other.0, other.1, other.2);
            assert_ne!(base, other);
        }
        assert_eq!(hash_of(base), hash_of(Specificity::from_counts(4, 5, 6)));
    }

    fn parse(parents: &[&str], text: &str) -> Vec<Selector> {
        let mut parent: Option<SelectorList> = None;
        for outer in parents {
            let list = parse_selector_list(outer, parent.as_ref())
                .unwrap_or_else(|error| panic!("`{outer}`: {error:?}"));
            parent = Some(SelectorList::new(list));
        }
        parse_selector_list(text, parent.as_ref())
            .unwrap_or_else(|error| panic!("`{text}`: {error:?}"))
    }

    // Selectors 4 §15: a list counts as its most specific selector.
    #[test]
    fn a_list_takes_its_most_specific_selector() {
        assert_eq!(Specificity::maximum(&[]), Specificity::default());
        for (text, expected) in [
            ("*", (0, 0, 0)),
            ("a, b c, d e f", (0, 0, 3)),
            ("a a a a, .b", (0, 1, 0)),
            (".a.a.a, #b", (1, 0, 0)),
            ("#a .b, #a c d", (1, 1, 0)),
            ("x, :where(#y)", (0, 0, 1)),
            (".c, .c", (0, 1, 0)),
        ] {
            let list = parse(&[], text);
            let maximum = Specificity::maximum(&list);
            assert_eq!(maximum.tuple(), expected, "`{text}`");
            let largest = list.iter().map(Selector::specificity).max();
            assert_eq!(Some(maximum), largest, "`{text}`");
            assert_eq!(SelectorList::new(list).specificity, maximum, "`{text}`");
        }
    }

    /// A JSON value (RFC 8259), enough to read the oracle files; div-style
    /// has no JSON crate.
    #[derive(Debug)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Map(Vec<(String, Json)>),
    }

    impl Json {
        fn field(&self, name: &str) -> &Json {
            let Json::Map(members) = self else {
                panic!("`{name}` asked of {self:?}");
            };
            members
                .iter()
                .find_map(|(key, value)| (key == name).then_some(value))
                .unwrap_or_else(|| panic!("no field `{name}`"))
        }

        fn items(&self) -> &[Json] {
            match self {
                Json::List(items) => items,
                other => panic!("not a list: {other:?}"),
            }
        }

        fn text(&self) -> &str {
            match self {
                Json::Text(text) => text,
                other => panic!("not text: {other:?}"),
            }
        }

        fn flag(&self) -> bool {
            match self {
                Json::Bool(flag) => *flag,
                other => panic!("not a boolean: {other:?}"),
            }
        }

        fn count(&self) -> u8 {
            match self {
                Json::Number(n) if n.fract() == 0.0 && (0.0..=255.0).contains(n) => *n as u8,
                other => panic!("not a count: {other:?}"),
            }
        }

        fn triple(&self) -> (u8, u8, u8) {
            match self.items() {
                [a, b, c] => (a.count(), b.count(), c.count()),
                other => panic!("not three counts: {other:?}"),
            }
        }
    }

    /// Reads one JSON document; every byte position it keeps is on a
    /// character boundary, since it only steps over whole characters.
    struct Reader<'a> {
        rest: &'a str,
    }

    impl Reader<'_> {
        fn document(text: &str) -> Result<Json, String> {
            let mut reader = Reader { rest: text };
            let value = reader.value()?;
            reader.blank();
            if reader.rest.is_empty() {
                Ok(value)
            } else {
                Err(format!("text after the value: {:.20}", reader.rest))
            }
        }

        fn blank(&mut self) {
            self.rest = self
                .rest
                .trim_start_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r'));
        }

        fn take(&mut self) -> Option<char> {
            let mut chars = self.rest.chars();
            let c = chars.next()?;
            self.rest = chars.as_str();
            Some(c)
        }

        fn eat(&mut self, wanted: char) -> Result<(), String> {
            self.blank();
            match self.take() {
                Some(c) if c == wanted => Ok(()),
                other => Err(format!("wanted `{wanted}`, found {other:?}")),
            }
        }

        /// After `open` was eaten: whether `close` follows at once.
        fn closes(&mut self, close: char) -> bool {
            self.blank();
            match self.rest.strip_prefix(close) {
                Some(after) => {
                    self.rest = after;
                    true
                }
                None => false,
            }
        }

        /// `,` before another item, or `close` at the end.
        fn more(&mut self, close: char) -> Result<bool, String> {
            self.blank();
            match self.take() {
                Some(',') => Ok(true),
                Some(c) if c == close => Ok(false),
                other => Err(format!("wanted `,` or `{close}`, found {other:?}")),
            }
        }

        fn value(&mut self) -> Result<Json, String> {
            self.blank();
            for (word, value) in [
                ("true", Json::Bool(true)),
                ("false", Json::Bool(false)),
                ("null", Json::Null),
            ] {
                if let Some(after) = self.rest.strip_prefix(word) {
                    self.rest = after;
                    return Ok(value);
                }
            }
            match self.rest.chars().next() {
                Some('{') => {
                    self.eat('{')?;
                    let mut members = Vec::new();
                    if !self.closes('}') {
                        loop {
                            let key = self.string()?;
                            self.eat(':')?;
                            members.push((key, self.value()?));
                            if !self.more('}')? {
                                break;
                            }
                        }
                    }
                    Ok(Json::Map(members))
                }
                Some('[') => {
                    self.eat('[')?;
                    let mut items = Vec::new();
                    if !self.closes(']') {
                        loop {
                            items.push(self.value()?);
                            if !self.more(']')? {
                                break;
                            }
                        }
                    }
                    Ok(Json::List(items))
                }
                Some('"') => self.string().map(Json::Text),
                Some('-' | '0'..='9') => {
                    let end = self
                        .rest
                        .find(|c: char| !matches!(c, '-' | '+' | '.' | 'e' | 'E' | '0'..='9'))
                        .unwrap_or(self.rest.len());
                    let (number, after) = self.rest.split_at(end);
                    self.rest = after;
                    number
                        .parse()
                        .map(Json::Number)
                        .map_err(|_| format!("bad number `{number}`"))
                }
                other => Err(format!("no value starts with {other:?}")),
            }
        }

        fn hex(&mut self) -> Result<u32, String> {
            let digits = self.rest.get(..4).ok_or("short `\\u` escape")?;
            if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("bad escape `{digits}`"));
            }
            let value =
                u32::from_str_radix(digits, 16).map_err(|_| format!("bad escape `{digits}`"))?;
            self.rest = &self.rest[4..];
            Ok(value)
        }

        fn string(&mut self) -> Result<String, String> {
            self.eat('"')?;
            let mut out = String::new();
            loop {
                let c = match self.take().ok_or("unclosed string")? {
                    '"' => return Ok(out),
                    '\\' => match self.take().ok_or("unclosed escape")? {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => {
                            let first = self.hex()?;
                            let code = if (0xd800..0xdc00).contains(&first) {
                                self.rest = self
                                    .rest
                                    .strip_prefix("\\u")
                                    .ok_or("high surrogate alone")?;
                                let second = self.hex()?;
                                if !(0xdc00..0xe000).contains(&second) {
                                    return Err("high surrogate alone".into());
                                }
                                0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)
                            } else {
                                first
                            };
                            char::from_u32(code).ok_or("low surrogate alone")?
                        }
                        same @ ('"' | '\\' | '/') => same,
                        other => return Err(format!("bad escape `\\{other}`")),
                    },
                    plain => plain,
                };
                out.push(c);
            }
        }
    }

    #[test]
    fn the_json_reader_handles_the_oracle_syntax() {
        let value = Reader::document(
            r#"{ "n": [0, 255, -1.5e2], "t\u00fc\ud83d\ude00": "a\"\\\/\n", "e": {}, "l": [], "f": [true, false, null] }"#,
        )
        .unwrap();
        assert_eq!(value.field("n").items()[1].count(), 255);
        assert_eq!(value.field("t\u{fc}\u{1f600}").text(), "a\"\\/\n");
        assert!(value.field("f").items()[0].flag());
        assert!(value.field("l").items().is_empty());
        for bad in [
            "",
            "[",
            "[1,]",
            "{\"a\"}",
            "\"\\ud800\"",
            "\"\\udc00\"",
            "{} {}",
            "nul",
            "\"\\u12\"",
            "\"\\u+fff\"",
        ] {
            assert!(Reader::document(bad).is_err(), "{bad}");
        }
    }

    fn oracle(relative: &str) -> Json {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Reader::document(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// `selector-specificity-v1`: Chromium 147's `(A, B, C)` for every
    /// selector of 93 accepted lists. A list's [`Specificity::maximum`] is
    /// the largest of its recorded triples by the order of Selectors 4 §15,
    /// and each recorded triple survives [`Specificity::from_counts`] and
    /// [`Specificity::tuple`].
    #[test]
    fn chromium_lists_take_their_largest_recorded_specificity() {
        let oracle = oracle("selector-specificity-v1/chromium-windows.json");
        assert_eq!(oracle.field("chromium").text(), "147.0.7727.50");
        let cases = oracle.field("accepted").items();
        assert_eq!(cases.len(), 93);
        let mut at_limit = 0;
        for case in cases {
            let text = case.field("selector").text();
            let parents: Vec<&str> = case
                .field("parents")
                .items()
                .iter()
                .map(Json::text)
                .collect();
            let recorded: Vec<(u8, u8, u8)> = case
                .field("specificity")
                .items()
                .iter()
                .map(Json::triple)
                .collect();
            let mut largest = (0, 0, 0);
            for &triple in &recorded {
                if order_of_section_15(triple, largest) == Ordering::Greater {
                    largest = triple;
                }
                let (a, b, c) = triple;
                assert_eq!(Specificity::from_counts(a, b, c).tuple(), triple);
            }
            let list = parse(&parents, text);
            assert_eq!(list.len(), recorded.len(), "`{text}` in {parents:?}");
            assert_eq!(
                Specificity::maximum(&list).tuple(),
                largest,
                "`{text}` in {parents:?}"
            );
            if recorded
                .iter()
                .any(|&(a, b, c)| a == 255 || b == 255 || c == 255)
            {
                at_limit += 1;
            }
        }
        assert_eq!(at_limit, 4, "the oracle's cases at the limit");
    }

    /// `specificity-pairs-v1`: which of two rules Chromium 147 applies, in
    /// both source orders. Taken here are the pairs where specificity alone
    /// decides: each rule has one selector (after nesting), both apply on
    /// their own, and both style the same element or pseudo-element. The
    /// winner must be the more specific; a tie, which order of appearance
    /// settles, must have equal values. Among them are 255, 256, 300 and
    /// 1000 classes against one ID, and 256 against 255 of a kind.
    #[test]
    fn chromium_winners_are_the_more_specific() {
        let oracle = oracle("specificity-pairs-v1/chromium-linux.json");
        assert_eq!(oracle.field("chromium").text(), "147.0.7727.50");
        let cases = oracle.field("results").items();
        assert_eq!(cases.len(), 79);
        let mut decided = Vec::new();
        for case in cases {
            let name = case.field("name").text();
            if !(case.field("a_alone").flag() && case.field("b_alone").flag()) {
                continue;
            }
            let rule = |side: &str| -> Option<Vec<Selector>> {
                let text = case.field(side).text();
                let (selectors, _) = text.rsplit_once('{')?;
                let selectors: Vec<&str> = selectors.split('{').map(str::trim).collect();
                let (own, parents) = selectors.split_last()?;
                let mut parent: Option<SelectorList> = None;
                for outer in parents {
                    parent = Some(SelectorList::new(
                        parse_selector_list(outer, parent.as_ref()).ok()?,
                    ));
                }
                parse_selector_list(own, parent.as_ref()).ok()
            };
            let (Some(a), Some(b)) = (rule("a"), rule("b")) else {
                continue;
            };
            let target = match case.field("pseudo") {
                Json::Null => None,
                pseudo => Some(
                    PseudoElement::from_css_name(pseudo.text().trim_start_matches(':'))
                        .unwrap_or_else(|| panic!("{name}: {pseudo:?}")),
                ),
            };
            let ([a], [b]) = (a.as_slice(), b.as_slice()) else {
                continue;
            };
            if a.pseudo_element != target || b.pseudo_element != target {
                continue;
            }
            let expected = match case.field("winner").text() {
                "A" => Ordering::Greater,
                "B" => Ordering::Less,
                "tie" => Ordering::Equal,
                other => panic!("{name}: winner {other}"),
            };
            let (a, b) = (
                Specificity::maximum(std::slice::from_ref(a)),
                Specificity::maximum(std::slice::from_ref(b)),
            );
            assert_eq!(a.cmp(&b), expected, "{name}: {a:?} vs {b:?}");
            decided.push(name);
        }
        for name in [
            "255 classes vs id",
            "256 classes vs id",
            "300 classes vs id",
            "1000 classes vs id",
            "256 classes vs 255 classes",
            "300 classes vs 299 classes",
            "256 classes vs 255 classes and type",
            "255 classes vs 254 classes",
            "256 ids vs 255 ids",
            "256 types vs 255 types",
            "256 attrs vs 255 attrs",
            "256 pseudo-classes vs 255",
            "255 classes and id vs 2 ids",
            "before 256 classes vs id",
        ] {
            assert!(decided.contains(&name), "{name} was not compared");
        }
        assert_eq!(decided.len(), 69);
    }
}

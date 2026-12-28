//! The specificity of selectors.
//!
//! Selectors Level 4, §15 ("Calculating a selector's specificity") counts
//! three things in a complex selector: ID selectors (A); class selectors,
//! attribute selectors and pseudo-classes (B); and type selectors and
//! pseudo-elements (C). The universal selector counts nothing, and a simple
//! selector that repeats counts each time it is written. `:is()`, `:not()`,
//! `:has()` and the selector argument of `:nth-child()` and
//! `:nth-last-child()` count as their most specific argument; `:where()`
//! (§4.4) counts nothing.
//!
//! CSS Cascade Level 5, §6.1 ("Cascade Sorting Order") compares
//! specificities component by component, A first. [`Specificity`] packs the
//! three counts so that comparing packed values does exactly that.
//!
//! Selectors 4 §15 lets an implementation limit each count, provided a value
//! past the limit is clamped to it and never overflows. Chromium 147 keeps
//! each count in 8 bits: the `selector-specificity-v1` oracle reports 300
//! classes as (0, 255, 0), 300 IDs as (255, 0, 0) and 300 type selectors as
//! (0, 0, 255). The `specificity-pairs-v1` oracle shows 255, 256, 300 and
//! 1000 classes each losing to one ID, 256 classes tying with 255 and 300
//! tying with 299. Each count here therefore saturates at 255 on its own and
//! never carries into the next one.
//!
//! Both functions take time linear in the selector's own structure: a
//! [`SelectorList`](super::SelectorList) inside a pseudo-class contributes
//! the largest specificity it computed once, when it was made, and is never
//! walked again.

use super::{Selector, Specificity};

use super::{Compound, PseudoClass, SimpleSelector};

/// The specificity of one complex selector: its subject compound, the
/// compounds to its left and the pseudo-element it ends in, if any.
///
/// The counts are those of Selectors 4 §15, each clamped at 255.
pub(super) fn of_selector(selector: &Selector) -> Specificity {
    let compounds = std::iter::once(&selector.subject)
        .chain(selector.ancestors.iter().map(|(_, compound)| compound));
    let simple = compounds.fold(Specificity::default(), |total, compound| {
        add(total, of_compound(compound))
    });
    // Selectors 4 §15: a pseudo-element counts as a type selector (C). The
    // `specificity-pairs-v1` oracle agrees: `div::before` beats `::before`,
    // `.a::before` beats `article div::before`, and `*::before` ties with
    // `::before`.
    match selector.pseudo_element {
        Some(_) => add(simple, Specificity(Specificity::TAG)),
        None => simple,
    }
}

/// The largest specificity among `selectors`, or zero when there are none.
///
/// Selectors 4 §15: the specificity in effect for a selector list is that of
/// its most specific selector. Selectors compare as CSS Cascade 5 §6.1 says,
/// which is the order of the packed value.
pub(super) fn of_list(selectors: &[Selector]) -> Specificity {
    selectors.iter().map(of_selector).max().unwrap_or_default()
}

/// The sum of a compound's simple selectors. Selectors 4 §15 counts every
/// simple selector as written, so `.a.a` counts two classes.
fn of_compound(compound: &Compound) -> Specificity {
    compound
        .simple
        .iter()
        .fold(Specificity::default(), |total, simple| {
            add(total, of_simple(simple))
        })
}

/// What one simple selector adds, by the categories of Selectors 4 §15.
fn of_simple(simple: &SimpleSelector) -> Specificity {
    match simple {
        // "Ignore the universal selector."
        SimpleSelector::Universal => Specificity::default(),
        // Type selectors count in C.
        SimpleSelector::Tag(_) => Specificity(Specificity::TAG),
        // ID selectors count in A.
        SimpleSelector::Id(_) => Specificity(Specificity::ID),
        // Class and attribute selectors count in B, whatever the matcher
        // or flag (the `selector-specificity-v1` oracle has each matcher and
        // the `i` flag at (0, 1, 0)).
        SimpleSelector::Class(_) | SimpleSelector::Attribute(_) => {
            Specificity(Specificity::CLASS_LIKE)
        }
        SimpleSelector::PseudoClass(pseudo) => of_pseudo_class(pseudo),
    }
}

/// What a pseudo-class adds.
///
/// Selectors 4 §15: a pseudo-class counts in B, except those that give
/// "evaluation contexts" to other selectors. Every variant is named so that
/// a new pseudo-class needs a decision here.
fn of_pseudo_class(pseudo: &PseudoClass) -> Specificity {
    match pseudo {
        // `:is()` and `:not()` count as the most specific complex selector of
        // their argument: the list's cached largest specificity.
        PseudoClass::Is(list) | PseudoClass::Not(list) => list.specificity,
        // §4.4 and §15: `:where()` counts zero, whatever its argument.
        PseudoClass::Where(_) => Specificity::default(),
        // `:has()` counts as its most specific relative selector. The
        // combinator that anchors it adds nothing (`:has(~ c)` is (0, 0, 1)
        // in the `selector-specificity-v1` oracle).
        PseudoClass::Has(relative) => relative
            .iter()
            .map(|one| of_selector(&one.selector))
            .max()
            .unwrap_or_default(),
        // `:nth-child()` and `:nth-last-child()` count as one pseudo-class,
        // plus the most specific selector of their `of S` argument if any.
        PseudoClass::NthChild { of, .. } | PseudoClass::NthLastChild { of, .. } => {
            let own = Specificity(Specificity::CLASS_LIKE);
            match of {
                Some(list) => add(own, list.specificity),
                None => own,
            }
        }
        // Every other pseudo-class, with or without arguments, counts once
        // in B. `:first-of-type` and `:last-of-type` are stored as the
        // `nth` forms and count the same.
        PseudoClass::Hover
        | PseudoClass::Active
        | PseudoClass::Focus
        | PseudoClass::FocusVisible
        | PseudoClass::FocusWithin
        | PseudoClass::Disabled
        | PseudoClass::Enabled
        | PseudoClass::Checked
        | PseudoClass::Indeterminate
        | PseudoClass::PlaceholderShown
        | PseudoClass::ReadOnly
        | PseudoClass::ReadWrite
        | PseudoClass::Required
        | PseudoClass::Invalid
        | PseudoClass::Open
        | PseudoClass::Modal
        | PseudoClass::PopoverOpen
        | PseudoClass::FirstChild
        | PseudoClass::LastChild
        | PseudoClass::OnlyChild
        | PseudoClass::Empty
        | PseudoClass::Root
        | PseudoClass::NthOfType { .. }
        | PseudoClass::NthLastOfType { .. }
        | PseudoClass::OnlyOfType
        | PseudoClass::Link
        | PseudoClass::Visited
        | PseudoClass::Optional
        | PseudoClass::Valid
        | PseudoClass::Lang(_) => Specificity(Specificity::CLASS_LIKE),
    }
}

/// The sum of two specificities, count by count, each count clamped at 255
/// (Selectors 4 §15: clamped to the limit, "and not overflow").
///
/// Each count fills its own mask, so the sum of two counts in place is at
/// most twice the mask, and clamping it to the mask is the same as clamping
/// the count to 255. Counts are never negative, so clamping each partial sum
/// gives the same result as clamping the exact total: the order in which
/// simple selectors are added does not matter.
fn add(left: Specificity, right: Specificity) -> Specificity {
    let count = |mask: u32| ((left.0 & mask) + (right.0 & mask)).min(mask);
    Specificity(
        count(Specificity::ID_MASK)
            | count(Specificity::CLASS_MASK)
            | count(Specificity::ELEMENT_MASK),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selector::{
        AttributeMatcher, AttributeSelector, Combinator, PseudoElement, RelativeSelector,
        SelectorList,
    };
    use crate::selector_parser::parse_selector_list;

    /// The selectors of `text`, nested in `parents` (outermost first), as
    /// a nested style rule's selector is read.
    fn parse_nested(parents: &[&str], text: &str) -> Vec<Selector> {
        let mut parent: Option<SelectorList> = None;
        for outer in parents {
            let list = parse_selector_list(outer, parent.as_ref())
                .unwrap_or_else(|error| panic!("parent `{outer}`: {error:?}"));
            parent = Some(SelectorList::new(list));
        }
        parse_selector_list(text, parent.as_ref())
            .unwrap_or_else(|error| panic!("`{text}`: {error:?}"))
    }

    /// The specificity of the one selector `text`.
    fn one(text: &str) -> (u8, u8, u8) {
        let list = parse_nested(&[], text);
        assert_eq!(list.len(), 1, "`{text}`");
        of_selector(&list[0]).tuple()
    }

    fn compound(simple: Vec<SimpleSelector>) -> Compound {
        Compound { simple }
    }

    fn selector(simple: Vec<SimpleSelector>) -> Selector {
        Selector {
            subject: compound(simple),
            ancestors: Vec::new(),
            pseudo_element: None,
        }
    }

    fn pseudo(pseudo: PseudoClass) -> SimpleSelector {
        SimpleSelector::PseudoClass(pseudo)
    }

    fn id() -> SimpleSelector {
        SimpleSelector::Id("i".into())
    }

    fn class() -> SimpleSelector {
        SimpleSelector::Class("c".into())
    }

    fn tag() -> SimpleSelector {
        SimpleSelector::Tag("t".into())
    }

    // Selectors 4 §15: A counts IDs, B classes, attributes and
    // pseudo-classes, C types and pseudo-elements; `*` counts nothing.
    #[test]
    fn each_simple_selector_counts_in_its_category() {
        let attribute = |matcher| {
            SimpleSelector::Attribute(AttributeSelector {
                name: "x".into(),
                matcher,
                case_insensitive: false,
            })
        };
        let cases = [
            (SimpleSelector::Universal, (0, 0, 0)),
            (tag(), (0, 0, 1)),
            (id(), (1, 0, 0)),
            (class(), (0, 1, 0)),
            (attribute(AttributeMatcher::Present), (0, 1, 0)),
            (attribute(AttributeMatcher::Exact("v".into())), (0, 1, 0)),
            (
                attribute(AttributeMatcher::Substring("v".into())),
                (0, 1, 0),
            ),
            (pseudo(PseudoClass::Hover), (0, 1, 0)),
        ];
        for (simple, expected) in cases {
            let label = format!("{simple:?}");
            assert_eq!(
                of_selector(&selector(vec![simple])).tuple(),
                expected,
                "{label}"
            );
        }
    }

    // Selectors 4 §15: every pseudo-class that is not an evaluation context
    // counts as one pseudo-class, arguments or not.
    #[test]
    fn plain_pseudo_classes_count_once() {
        let plain = [
            PseudoClass::Hover,
            PseudoClass::Active,
            PseudoClass::Focus,
            PseudoClass::FocusVisible,
            PseudoClass::FocusWithin,
            PseudoClass::Disabled,
            PseudoClass::Enabled,
            PseudoClass::Checked,
            PseudoClass::Indeterminate,
            PseudoClass::PlaceholderShown,
            PseudoClass::ReadOnly,
            PseudoClass::ReadWrite,
            PseudoClass::Required,
            PseudoClass::Invalid,
            PseudoClass::Open,
            PseudoClass::Modal,
            PseudoClass::PopoverOpen,
            PseudoClass::FirstChild,
            PseudoClass::LastChild,
            PseudoClass::OnlyChild,
            PseudoClass::Empty,
            PseudoClass::Root,
            PseudoClass::NthChild {
                step: 2,
                offset: 1,
                of: None,
            },
            PseudoClass::NthLastChild {
                step: 0,
                offset: 3,
                of: None,
            },
            PseudoClass::NthOfType { step: 0, offset: 1 },
            PseudoClass::NthLastOfType { step: 0, offset: 1 },
            PseudoClass::OnlyOfType,
            PseudoClass::Link,
            PseudoClass::Visited,
            PseudoClass::Optional,
            PseudoClass::Valid,
            PseudoClass::Lang(vec!["en".into(), "fr".into()]),
        ];
        for one in plain {
            let label = format!("{one:?}");
            assert_eq!(
                of_selector(&selector(vec![pseudo(one)])).tuple(),
                (0, 1, 0),
                "{label}"
            );
        }
    }

    // Selectors 4 §15, its examples, and Note: "Repeated occurrences of the
    // same simple selector are allowed and do increase specificity."
    #[test]
    fn the_examples_of_selectors_4() {
        for (text, expected) in [
            ("*", (0, 0, 0)),
            ("LI", (0, 0, 1)),
            ("UL LI", (0, 0, 2)),
            ("UL OL+LI", (0, 0, 3)),
            ("H1 + *[REL=up]", (0, 1, 1)),
            ("UL OL LI.red", (0, 1, 3)),
            ("LI.red.level", (0, 2, 1)),
            ("#x34y", (1, 0, 0)),
            ("#s12:not(FOO)", (1, 0, 1)),
            (".foo :is(.bar, #baz)", (1, 1, 0)),
            (":is(em, #foo)", (1, 0, 0)),
            (".qux:where(em, #foo#bar#baz)", (0, 1, 0)),
            (":nth-child(even of li, .item)", (0, 2, 0)),
            (":not(em, strong#foo)", (1, 0, 1)),
            (".a.a.a", (0, 3, 0)),
            ("#a#a", (2, 0, 0)),
        ] {
            assert_eq!(one(text), expected, "`{text}`");
        }
    }

    // Selectors 4 §15: the evaluation-context pseudo-classes.
    #[test]
    fn pseudo_classes_with_selector_arguments() {
        for (text, expected) in [
            (":is(.a, #b, c)", (1, 0, 0)),
            (":is(.a.b, c d e)", (0, 2, 0)),
            (":not(.a, b c)", (0, 1, 0)),
            (":where(#a, .b)", (0, 0, 0)),
            ("a:where(#a) .b", (0, 1, 1)),
            (":has(> .a, + #b c)", (1, 0, 1)),
            (":has(~ c)", (0, 0, 1)),
            (":nth-child(2n of .a, #b)", (1, 1, 0)),
            (":nth-last-child(1 of a b)", (0, 1, 2)),
            (":nth-last-child(1)", (0, 1, 0)),
            (":nth-of-type(2)", (0, 1, 0)),
            (":first-of-type:last-of-type", (0, 2, 0)),
            (":is(:is(:is(#a)))", (1, 0, 0)),
            (":not(:where(#a))", (0, 0, 0)),
        ] {
            assert_eq!(one(text), expected, "`{text}`");
        }
    }

    // Selectors 4 §15: a pseudo-element counts as a type selector; the
    // `specificity-pairs-v1` oracle shows it for `::before`, `::after` and
    // `::first-letter`, and that the CSS2 single colon counts the same.
    #[test]
    fn a_pseudo_element_counts_as_a_type() {
        for (text, expected) in [
            ("::before", (0, 0, 1)),
            ("*::after", (0, 0, 1)),
            ("div::first-letter", (0, 0, 2)),
            ("div:first-letter", (0, 0, 2)),
            (".a:before", (0, 1, 1)),
            ("dialog.a::backdrop", (0, 1, 2)),
        ] {
            assert_eq!(one(text), expected, "`{text}`");
        }
        let mut built = selector(vec![SimpleSelector::Universal]);
        built.pseudo_element = Some(PseudoElement::Marker);
        assert_eq!(of_selector(&built).tuple(), (0, 0, 1));
    }

    // Selectors 4 §15: a list's specificity is its most specific
    // selector's; with no selector it is zero.
    #[test]
    fn a_list_has_its_largest_specificity() {
        assert_eq!(of_list(&[]), Specificity::default());
        assert_eq!(of_list(&parse_nested(&[], "a, .b, c d")).tuple(), (0, 1, 0));
        assert_eq!(of_list(&parse_nested(&[], "#a, .b.c.d")).tuple(), (1, 0, 0));
        assert_eq!(
            of_list(&parse_nested(&[], ".a .b .c, .d.e, f g h i")).tuple(),
            (0, 3, 0)
        );
        // CSS Cascade 5 §6.1: A decides before B, B before C.
        assert_eq!(
            of_list(&parse_nested(&[], "a a a a a, .b, x .c")).tuple(),
            (0, 1, 1)
        );
    }

    // Selectors 4 §15 and the `selector-specificity-v1` oracle: each count
    // stops at 255 and never carries into the next one.
    #[test]
    fn each_count_is_clamped_at_255_alone() {
        assert_eq!(one(&".c".repeat(256)), (0, 255, 0));
        assert_eq!(one(&"#i".repeat(1000)), (255, 0, 0));
        assert_eq!(one("a ".repeat(400).trim_end()), (0, 0, 255));
        let all = "a ".repeat(300) + &"#i".repeat(300) + &".c".repeat(300);
        assert_eq!(one(&all), (255, 255, 255));
        // A clamped count leaves the others as they are, whatever the order.
        for text in [
            ".c".repeat(255) + " :is(.d e)",
            ":is(.d e) ".to_owned() + &".c".repeat(255),
            ":is(.d e)".to_owned() + &".c".repeat(300),
            ".c".repeat(300) + ":is(.d e)",
        ] {
            assert_eq!(one(&text), (0, 255, 1), "{} bytes", text.len());
        }
        // The sum inside an argument is clamped too.
        let inner = format!(":is({})", ".c".repeat(300));
        assert_eq!(one(&inner), (0, 255, 0));
        let nth = format!(":nth-child(1 of {})", ".c".repeat(255));
        assert_eq!(one(&nth), (0, 255, 0));
    }

    // CSS Cascade 5 §6.1: comparing packed values compares A, then B,
    // then C.
    #[test]
    fn packed_values_compare_count_by_count() {
        let types = "a ".repeat(300);
        let classes = ".a".repeat(300) + " b";
        let texts: [&str; 10] = [
            "*",
            "a",
            types.trim_end(),
            ".a",
            ".a b",
            &classes,
            "#a",
            "#a b",
            "#a .b",
            "#a#b",
        ];
        let ordered = texts.map(|text| of_selector(&parse_nested(&[], text)[0]));
        for pair in ordered.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{:?} < {:?}",
                pair[0].tuple(),
                pair[1].tuple()
            );
        }
    }

    // A nested rule's `&` stands for `:is(<parent>)`, so it counts as the
    // parent's most specific selector (`selector-specificity-v1`, nested
    // cases).
    #[test]
    fn nesting_counts_the_parent_list() {
        assert_eq!(
            of_list(&parse_nested(&[".a, #b"], "& &")).tuple(),
            (2, 0, 0)
        );
        assert_eq!(of_list(&parse_nested(&[".a, #b"], ".c")).tuple(), (1, 1, 0));
        assert_eq!(
            of_list(&parse_nested(&[".a, #b"], ":where(&) .c")).tuple(),
            (0, 1, 0)
        );
        assert_eq!(
            of_list(&parse_nested(&[".a", "&:hover"], "> .c")).tuple(),
            (0, 3, 0)
        );
    }

    // `:has()` arguments are plain selectors, built here by hand with a
    // pseudo-element-free relative selector of each combinator.
    #[test]
    fn has_takes_its_most_specific_relative_selector() {
        let relative = |combinator, simple| RelativeSelector {
            combinator,
            selector: selector(simple),
        };
        let has = PseudoClass::Has(vec![
            relative(Combinator::Child, vec![class(), class()]),
            relative(Combinator::NextSibling, vec![tag(), id()]),
            relative(Combinator::Descendant, vec![tag()]),
        ]);
        assert_eq!(
            of_selector(&selector(vec![tag(), pseudo(has)])).tuple(),
            (1, 0, 2)
        );
        let empty = PseudoClass::Has(Vec::new());
        assert_eq!(
            of_selector(&selector(vec![pseudo(empty)])).tuple(),
            (0, 0, 0)
        );
        let mut deep = selector(vec![class()]);
        deep.ancestors = vec![
            (Combinator::Child, compound(vec![id()])),
            (Combinator::SubsequentSibling, compound(vec![tag()])),
        ];
        let has = PseudoClass::Has(vec![relative(Combinator::Descendant, vec![class()])]);
        deep.ancestors[1].1.simple.push(pseudo(has));
        assert_eq!(of_selector(&deep).tuple(), (1, 2, 1));
    }

    // A shared list is counted from its cached value. Forty levels of
    // `& &` stand for 2^40 copies of the innermost selector; walking them
    // would never finish.
    #[test]
    fn shared_lists_are_not_walked_again() {
        let mut list = SelectorList::new(vec![selector(vec![id(), class(), tag()])]);
        for _ in 0..40 {
            let twice = selector(vec![
                pseudo(PseudoClass::Is(list.clone())),
                pseudo(PseudoClass::Is(list.clone())),
            ]);
            list = SelectorList::new(vec![twice]);
        }
        assert_eq!(of_list(&list).tuple(), (255, 255, 255));
        let not = selector(vec![pseudo(PseudoClass::Not(list.clone()))]);
        assert_eq!(of_selector(&not).tuple(), (255, 255, 255));
        let nth = selector(vec![pseudo(PseudoClass::NthLastChild {
            step: 1,
            offset: 0,
            of: Some(list.clone()),
        })]);
        assert_eq!(of_selector(&nth).tuple(), (255, 255, 255));
        let where_ = selector(vec![pseudo(PseudoClass::Where(list))]);
        assert_eq!(of_selector(&where_).tuple(), (0, 0, 0));
    }

    /// A JSON value, read by [`parse_json`]: enough of RFC 8259 for the
    /// oracle files, which div-style cannot read with a JSON crate.
    #[derive(Debug)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no member `{key}`")),
                other => panic!("`{key}` of a non-object {other:?}"),
            }
        }

        fn array(&self) -> &[Json] {
            match self {
                Json::Array(items) => items,
                other => panic!("expected an array, found {other:?}"),
            }
        }

        fn str(&self) -> &str {
            match self {
                Json::String(text) => text,
                other => panic!("expected a string, found {other:?}"),
            }
        }

        fn bool(&self) -> bool {
            match self {
                Json::Bool(value) => *value,
                other => panic!("expected a boolean, found {other:?}"),
            }
        }

        fn count(&self) -> u8 {
            match self {
                Json::Number(value) if value.fract() == 0.0 && (0.0..=255.0).contains(value) => {
                    *value as u8
                }
                other => panic!("expected a count, found {other:?}"),
            }
        }

        fn optional_str(&self) -> Option<&str> {
            match self {
                Json::Null => None,
                other => Some(other.str()),
            }
        }
    }

    /// Read JSON text (RFC 8259).
    fn parse_json(text: &str) -> Result<Json, String> {
        let mut reader = JsonReader { text, at: 0 };
        let value = reader.value()?;
        reader.space();
        if reader.at != text.len() {
            return Err(format!("trailing text at byte {}", reader.at));
        }
        Ok(value)
    }

    struct JsonReader<'a> {
        text: &'a str,
        at: usize,
    }

    impl JsonReader<'_> {
        fn peek(&self) -> Option<char> {
            self.text[self.at..].chars().next()
        }

        fn next(&mut self) -> Option<char> {
            let c = self.peek()?;
            self.at += c.len_utf8();
            Some(c)
        }

        fn space(&mut self) {
            while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
                self.at += 1;
            }
        }

        fn expect(&mut self, wanted: char) -> Result<(), String> {
            self.space();
            match self.next() {
                Some(c) if c == wanted => Ok(()),
                other => Err(format!(
                    "expected `{wanted}` at byte {}, found {other:?}",
                    self.at
                )),
            }
        }

        fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
            if self.text[self.at..].starts_with(word) {
                self.at += word.len();
                Ok(value)
            } else {
                Err(format!("unexpected text at byte {}", self.at))
            }
        }

        fn value(&mut self) -> Result<Json, String> {
            self.space();
            match self.peek() {
                Some('{') => self.object(),
                Some('[') => self.array(),
                Some('"') => self.string().map(Json::String),
                Some('t') => self.literal("true", Json::Bool(true)),
                Some('f') => self.literal("false", Json::Bool(false)),
                Some('n') => self.literal("null", Json::Null),
                Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
                other => Err(format!("unexpected {other:?} at byte {}", self.at)),
            }
        }

        fn object(&mut self) -> Result<Json, String> {
            self.expect('{')?;
            let mut members = Vec::new();
            self.space();
            if self.peek() == Some('}') {
                self.at += 1;
                return Ok(Json::Object(members));
            }
            loop {
                self.space();
                let name = self.string()?;
                self.expect(':')?;
                members.push((name, self.value()?));
                self.space();
                match self.next() {
                    Some(',') => continue,
                    Some('}') => return Ok(Json::Object(members)),
                    other => return Err(format!("unexpected {other:?} in an object")),
                }
            }
        }

        fn array(&mut self) -> Result<Json, String> {
            self.expect('[')?;
            let mut items = Vec::new();
            self.space();
            if self.peek() == Some(']') {
                self.at += 1;
                return Ok(Json::Array(items));
            }
            loop {
                items.push(self.value()?);
                self.space();
                match self.next() {
                    Some(',') => continue,
                    Some(']') => return Ok(Json::Array(items)),
                    other => return Err(format!("unexpected {other:?} in an array")),
                }
            }
        }

        fn number(&mut self) -> Result<Json, String> {
            let start = self.at;
            while matches!(self.peek(), Some('-' | '+' | '.' | 'e' | 'E' | '0'..='9')) {
                self.at += 1;
            }
            let digits = &self.text[start..self.at];
            digits
                .parse()
                .map(Json::Number)
                .map_err(|_| format!("bad number `{digits}`"))
        }

        fn hex4(&mut self) -> Result<u32, String> {
            let digits = self
                .text
                .get(self.at..self.at + 4)
                .ok_or_else(|| "short `\\u` escape".to_owned())?;
            let value = u32::from_str_radix(digits, 16)
                .map_err(|_| format!("bad `\\u` escape `{digits}`"))?;
            self.at += 4;
            Ok(value)
        }

        fn string(&mut self) -> Result<String, String> {
            self.expect('"')?;
            let mut out = String::new();
            loop {
                match self.next().ok_or("unterminated string")? {
                    '"' => return Ok(out),
                    '\\' => {
                        let escaped = match self.next().ok_or("unterminated escape")? {
                            '"' => '"',
                            '\\' => '\\',
                            '/' => '/',
                            'b' => '\u{8}',
                            'f' => '\u{c}',
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            'u' => {
                                let high = self.hex4()?;
                                let code = if (0xd800..0xdc00).contains(&high) {
                                    if !self.text[self.at..].starts_with("\\u") {
                                        return Err("lone surrogate".into());
                                    }
                                    self.at += 2;
                                    let low = self.hex4()?;
                                    if !(0xdc00..0xe000).contains(&low) {
                                        return Err("bad surrogate pair".into());
                                    }
                                    0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
                                } else {
                                    high
                                };
                                char::from_u32(code).ok_or("lone surrogate")?
                            }
                            other => return Err(format!("bad escape `\\{other}`")),
                        };
                        out.push(escaped);
                    }
                    c => out.push(c),
                }
            }
        }
    }

    #[test]
    fn the_json_reader_reads_what_the_oracles_use() {
        let value = parse_json(r#" {"a": [1, -2.5e1, true, false, null], "b\u00e9\ud83d\ude00": "x\"\\\/\n", "c": {}} "#)
            .unwrap();
        assert_eq!(value.get("a").array().len(), 5);
        assert_eq!(value.get("a").array()[0].count(), 1);
        assert_eq!(value.get("b\u{e9}\u{1f600}").str(), "x\"\\/\n");
        for bad in ["", "[1,", "{\"a\" 1}", "\"\\ud800\"", "[1] 2", "tru"] {
            assert!(parse_json(bad).is_err(), "{bad}");
        }
    }

    /// An oracle file under `tests/fidelity/fixtures`, read at run time.
    fn oracle(relative: &str) -> Json {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        parse_json(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// `selector-specificity-v1`: the specificity DevTools reports in
    /// Chromium 147 for each selector of each accepted list, after nesting
    /// in its parent rules. Each selector must have it, and the list the
    /// largest of them.
    #[test]
    fn chromium_reports_these_specificities() {
        let oracle = oracle("selector-specificity-v1/chromium-windows.json");
        assert_eq!(oracle.get("chromium").str(), "147.0.7727.50");
        let cases = oracle.get("accepted").array();
        assert_eq!(cases.len(), 93);
        let mut clamped = 0;
        for case in cases {
            let text = case.get("selector").str();
            let parents: Vec<&str> = case.get("parents").array().iter().map(Json::str).collect();
            let list = parse_nested(&parents, text);
            let expected: Vec<(u8, u8, u8)> = case
                .get("specificity")
                .array()
                .iter()
                .map(|tuple| {
                    let counts = tuple.array();
                    assert_eq!(counts.len(), 3);
                    (counts[0].count(), counts[1].count(), counts[2].count())
                })
                .collect();
            let actual: Vec<(u8, u8, u8)> =
                list.iter().map(|one| of_selector(one).tuple()).collect();
            assert_eq!(actual, expected, "`{text}` in {parents:?}");
            let largest = expected.iter().copied().max().unwrap_or((0, 0, 0));
            assert_eq!(of_list(&list).tuple(), largest, "`{text}` in {parents:?}");
            if expected
                .iter()
                .any(|&(a, b, c)| a == 255 || b == 255 || c == 255)
            {
                clamped += 1;
            }
        }
        assert_eq!(clamped, 4, "the oracle's clamped cases");
    }

    /// The probe element of `specificity-pairs-v1`, as its page writes it.
    const PROBE: &str = r#"<div id=x class="a b c" data-k=v lang=en>"#;

    /// Whether a selector without combinators matches the probe, `None`
    /// when it has parts this test does not evaluate.
    fn matches_probe(selector: &Selector) -> Option<bool> {
        if !selector.ancestors.is_empty() || selector.pseudo_element.is_some() {
            return None;
        }
        let attribute = |name: &str| match name {
            "id" => Some("x"),
            "class" => Some("a b c"),
            "data-k" => Some("v"),
            "lang" => Some("en"),
            _ => None,
        };
        let mut all = true;
        for simple in &selector.subject.simple {
            all &= match simple {
                SimpleSelector::Universal => true,
                SimpleSelector::Tag(name) => name == "div",
                SimpleSelector::Id(name) => name == "x",
                SimpleSelector::Class(name) => ["a", "b", "c"].contains(&name.as_str()),
                SimpleSelector::Attribute(AttributeSelector {
                    name,
                    matcher: AttributeMatcher::Present,
                    ..
                }) => attribute(name.as_str()).is_some(),
                SimpleSelector::Attribute(AttributeSelector {
                    name,
                    matcher: AttributeMatcher::Exact(value),
                    case_insensitive: false,
                }) => attribute(name.as_str()) == Some(value.as_str()),
                _ => return None,
            };
        }
        Some(all)
    }

    /// A rule of `specificity-pairs-v1`: `S { decl }` or nested
    /// `P { Q { decl } }`. Returns the selectors of the innermost rule, or
    /// the parser's error.
    fn rule_selectors(rule: &str) -> Result<Vec<Selector>, String> {
        let parts: Vec<&str> = rule.split('{').map(str::trim).collect();
        let (_, selectors) = parts.split_last().ok_or("no rule")?;
        let mut parent: Option<SelectorList> = None;
        let mut list = Vec::new();
        for text in selectors {
            list = parse_selector_list(text, parent.as_ref()).map_err(|error| error.message)?;
            parent = Some(SelectorList::new(list.clone()));
        }
        Ok(list)
    }

    /// The specificity a rule applies with: that of its most specific
    /// selector that matches (Selectors 4 §15). A one-selector rule
    /// matches, since the oracle records that it applies alone.
    fn rule_specificity(selectors: &[Selector], name: &str) -> Specificity {
        if let [only] = selectors {
            return of_selector(only);
        }
        selectors
            .iter()
            .filter(|one| {
                matches_probe(one)
                    .unwrap_or_else(|| panic!("{name}: cannot tell whether {one:?} matches"))
            })
            .map(of_selector)
            .max()
            .unwrap_or_else(|| panic!("{name}: no selector matches"))
    }

    /// `specificity-pairs-v1`: which of two rules wins in Chromium 147, in
    /// both source orders. Where specificity decides (both rules apply
    /// alone and style the same target), the winner's specificity must be
    /// larger, and a tie must have equal ones (CSS Cascade 5 §6.1: equal
    /// specificity falls to order of appearance).
    #[test]
    fn chromium_cascade_winners_follow_specificity() {
        let oracle = oracle("specificity-pairs-v1/chromium-linux.json");
        assert_eq!(oracle.get("chromium").str(), "147.0.7727.50");
        assert!(oracle.get("page").str().contains(PROBE));
        let cases = oracle.get("results").array();
        assert_eq!(cases.len(), 79);
        let (mut compared, mut not_alone, mut other_target, mut rejected) =
            (0, Vec::new(), Vec::new(), Vec::new());
        for case in cases {
            let name = case.get("name").str();
            let winner = case.get("winner").str();
            let (a_alone, b_alone) = (case.get("a_alone").bool(), case.get("b_alone").bool());
            if !(a_alone && b_alone) {
                // Specificity cannot decide: only one rule applies.
                let applies = if a_alone { "A" } else { "B" };
                assert!(a_alone || b_alone, "{name}");
                assert_eq!(winner, applies, "{name}");
                not_alone.push(name);
                continue;
            }
            let (a, b) = match (
                rule_selectors(case.get("a").str()),
                rule_selectors(case.get("b").str()),
            ) {
                (Ok(a), Ok(b)) => (a, b),
                _ => {
                    rejected.push(name);
                    continue;
                }
            };
            let pseudo = case.get("pseudo").optional_str().map(|text| {
                PseudoElement::from_css_name(text.trim_start_matches(':'))
                    .unwrap_or_else(|| panic!("{name}: pseudo-element {text}"))
            });
            let targets = |list: &[Selector]| list.iter().all(|one| one.pseudo_element == pseudo);
            if !(targets(a.as_slice()) && targets(b.as_slice())) {
                // One rule styles the element and the probe reads its
                // pseudo-element, which inherits: not a specificity match-up.
                other_target.push(name);
                continue;
            }
            let (a, b) = (rule_specificity(&a, name), rule_specificity(&b, name));
            let expected = match winner {
                "A" => std::cmp::Ordering::Greater,
                "B" => std::cmp::Ordering::Less,
                "tie" => std::cmp::Ordering::Equal,
                other => panic!("{name}: winner {other}"),
            };
            assert_eq!(
                a.cmp(&b),
                expected,
                "{name}: {:?} vs {:?}",
                a.tuple(),
                b.tuple()
            );
            compared += 1;
        }
        // The cases that do not compare specificity, named so that none is
        // left out by accident.
        assert_eq!(
            not_alone,
            [
                "nest amp twice",
                "nest amp twice vs 3",
                "after vs before rule"
            ]
        );
        assert_eq!(other_target, ["first-letter vs element id"]);
        // Div rejects `&` outside a nested rule; Chromium reads it as
        // `:scope`.
        assert_eq!(rejected, ["top-level amp", "top-level amp vs class"]);
        assert_eq!(compared, 73);
    }
}

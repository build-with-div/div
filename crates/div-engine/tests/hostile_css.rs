//! No sheet may crash or hang an app when its rules are matched and its
//! values computed. The limits of the parser are in `div-style`'s test of
//! the same name.

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::selector::{Combinator, Compound, Selector, SimpleSelector};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::StyleSheet;
use div_style::MAX_SUBSTITUTED_BYTES;

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(320.0, 200.0, 1.0).unwrap()).unwrap()
}

fn child(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, class: &str) -> NodeHandle {
    let element = engine.create_element(tag).unwrap();
    engine.set_attribute(element, "class", class).unwrap();
    engine.append_child(parent, element).unwrap();
    element
}

/// `depth` nested `div`s, the innermost last.
fn chain(engine: &mut Engine, depth: usize) -> NodeHandle {
    let mut parent = engine.root();
    for _ in 0..depth {
        parent = child(engine, parent, ElementTag::Div, "");
    }
    parent
}

fn adopt(engine: &mut Engine, css: &str) {
    engine
        .adopt_style_sheet(&StyleSheet::from_css(css).0)
        .unwrap();
}

/// The `z-index` that `css` gives an element.
fn z_index(css: &str) -> Option<i32> {
    let mut engine = engine();
    adopt(&mut engine, css);
    let root = engine.root();
    let element = child(&mut engine, root, ElementTag::Div, "a");
    engine.update().unwrap();
    engine.computed_style(element).unwrap().z_index
}

#[test]
fn a_calculated_z_index_keeps_every_digit() {
    for (value, wanted) in [
        ("calc(var(--z) + 1)", 100_000_000),
        ("calc(var(--z) + 2)", 100_000_001),
        ("calc(var(--z) * 1000)", i32::MAX),
        ("calc(var(--z) * -1000)", i32::MIN),
        ("calc(infinity)", i32::MAX),
        ("calc(-infinity)", i32::MIN),
        ("calc(3 / 2)", 2),
        ("9999999999", i32::MAX),
    ] {
        let css = format!(".a {{ --z: 99999999; z-index: {value} }}");
        assert_eq!(z_index(&css), Some(wanted), "{value}");
    }
}

#[test]
fn an_endless_number_of_columns_is_laid_out() {
    for value in ["calc(infinity)", "calc(1e30 * 1e30)", "4294967295"] {
        let mut engine = engine();
        adopt(&mut engine, &format!(".a {{ column-count: {value} }}"));
        let root = engine.root();
        let element = child(&mut engine, root, ElementTag::Div, "a");
        let text = engine.create_text("some words in columns").unwrap();
        engine.append_child(element, text).unwrap();
        engine.update().unwrap();
        let count = engine.computed_style(element).unwrap().column_count;
        assert!(count >= Some(i32::MAX as u32), "{value}: {count:?}");
    }
}

#[test]
fn a_selector_that_fails_looks_at_each_ancestor_once() {
    let mut engine = engine();
    let mut parent = chain(&mut engine, 60);
    // Siblings on every level multiply the ways too.
    for _ in 0..20 {
        for _ in 0..20 {
            child(&mut engine, parent, ElementTag::Span, "");
        }
        parent = child(&mut engine, parent, ElementTag::Span, "");
    }
    let matches = |selector: &str| {
        let selector = &parse_selector_list(selector, None).unwrap()[0];
        engine.matches_selector(parent, selector).unwrap()
    };
    let divs = "div ".repeat(12);
    assert!(matches(&format!("{divs} span")));
    assert!(!matches(&format!(".missing {divs} span")));
    let levels = "span ~ span > ".repeat(15);
    assert!(matches(&format!("{levels} span")));
    assert!(!matches(&format!(".missing ~ {levels} span")));
    assert!(!matches(&format!(
        ".missing {} span",
        "span ~ span ".repeat(15)
    )));
    let chain = "* + ".repeat(20);
    assert!(matches(&format!("{chain} *")));
    assert!(!matches(&format!("* + {chain} *")));
    // `:has()` goes the same ways.
    let selector = format!("div:has(.missing {divs} span)");
    let selector = &parse_selector_list(&selector, None).unwrap()[0];
    let top = engine.first_child(engine.root()).unwrap().unwrap();
    assert!(!engine.matches_selector(top, selector).unwrap());
}

#[test]
fn nested_lists_are_matched_once_for_each_element() {
    let mut engine = engine();
    let inner = chain(&mut engine, 40);
    let nested = |open: &str, inner: &str, close: &str, depth: usize| {
        format!("{}{inner}{}", open.repeat(depth), close.repeat(depth))
    };
    for selector in [
        nested(":is(", "div .missing", " div)", 30),
        nested(":not(div ", ".missing", " div)", 30),
        nested(":nth-child(1 of ", ".missing", ")", 30),
    ] {
        let list = parse_selector_list(&selector, None).unwrap();
        engine.matches_selector(inner, &list[0]).unwrap();
    }
    // As nested rules, which the cascade indexes too.
    adopt(
        &mut engine,
        &format!("div {{ {} }}", nested("& & {", "z-index: 1", "}", 18)),
    );
    adopt(
        &mut engine,
        &format!(
            ".missing {{ {} }}",
            nested("& div, div & {", "z-index: 2", "}", 18)
        ),
    );
    engine.update().unwrap();
    assert_eq!(engine.computed_style(inner).unwrap().z_index, Some(1));
}

/// One element of a tree for [`matching_is_that_of_the_definition`].
struct Element {
    handle: NodeHandle,
    class: usize,
    parent: Option<usize>,
    /// The sibling before it.
    previous: Option<usize>,
}

/// Selectors 4, written down directly: every way to choose the elements.
fn defined(
    tree: &[Element],
    at: usize,
    rest: &[(Combinator, Compound)],
    anchor: Option<(usize, Combinator)>,
) -> bool {
    let walk = |step: fn(&Element) -> Option<usize>| {
        std::iter::successors(step(&tree[at]), move |&next| step(&tree[next]))
    };
    let related = |combinator| -> Vec<usize> {
        match combinator {
            Combinator::Child => tree[at].parent.into_iter().collect(),
            Combinator::Descendant => walk(|element| element.parent).collect(),
            Combinator::NextSibling => tree[at].previous.into_iter().collect(),
            Combinator::SubsequentSibling => walk(|element| element.previous).collect(),
        }
    };
    let Some(((combinator, compound), further)) = rest.split_first() else {
        return anchor.is_none_or(|(anchor, combinator)| related(combinator).contains(&anchor));
    };
    related(*combinator)
        .into_iter()
        .any(|next| is(&tree[next], compound) && defined(tree, next, further, anchor))
}

fn is(element: &Element, compound: &Compound) -> bool {
    compound.simple.iter().all(|simple| match simple {
        SimpleSelector::Class(class) => class[1..].parse() == Ok(element.class),
        SimpleSelector::Universal => true,
        other => panic!("{other:?}"),
    })
}

#[test]
fn matching_is_that_of_the_definition() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = move |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut found = [0; 2];
    for _ in 0..30 {
        let mut engine = engine();
        let mut tree: Vec<Element> = Vec::new();
        for index in 0..24_usize {
            // Often a sibling of the one before, so that there are rows long
            // enough for a selector to fail at one place and match at another.
            let parent = index.checked_sub(1).map(|last| match below(4) {
                0 => last,
                1 => last - below(index.min(4)),
                _ => tree[last].parent.unwrap_or(last),
            });
            let class = below(3);
            let parent_handle = parent.map_or(engine.root(), |parent| tree[parent].handle);
            let name = format!("c{class}");
            tree.push(Element {
                handle: child(&mut engine, parent_handle, ElementTag::Div, &name),
                class,
                parent,
                previous: (0..index).rev().find(|&other| tree[other].parent == parent),
            });
        }
        for _ in 0..60 {
            let compound = |below: &mut dyn FnMut(usize) -> usize| match below(5) {
                0 => "*".to_owned(),
                _ => format!(".c{}", below(3)),
            };
            let mut text = compound(&mut below);
            for _ in 0..below(6) {
                text += [" ", " > ", " + ", " ~ "][below(4)];
                text += &compound(&mut below);
            }
            let selector = &parse_selector_list(&text, None).unwrap()[0];
            let start = [" ", "> ", "+ ", "~ "][below(4)];
            let has = format!(":has({start}{text})");
            let has = &parse_selector_list(&has, None).unwrap()[0];
            let combinator = match start {
                " " => Combinator::Descendant,
                "> " => Combinator::Child,
                "+ " => Combinator::NextSibling,
                _ => Combinator::SubsequentSibling,
            };
            let defined_at = |at: usize, anchor, selector: &Selector| {
                is(&tree[at], &selector.subject) && defined(&tree, at, &selector.ancestors, anchor)
            };
            for (at, element) in tree.iter().enumerate() {
                let wanted = defined_at(at, None, selector);
                found[usize::from(wanted)] += 1;
                let got = engine.matches_selector(element.handle, selector).unwrap();
                assert_eq!(got, wanted, "`{text}` at {at}");
                let wanted = (0..tree.len())
                    .any(|other| defined_at(other, Some((at, combinator)), selector));
                found[usize::from(wanted)] += 1;
                let got = engine.matches_selector(element.handle, has).unwrap();
                assert_eq!(got, wanted, "`:has({start}{text})` at {at}");
            }
        }
    }
    assert!(found.iter().all(|count| *count > 5_000), "{found:?}");
}

/// `--a0: <first>; --a1: var(--a0) var(--a0); ...` up to `--a{count}`.
fn doubling(first: &str, count: usize) -> String {
    let steps = (1..=count).map(|step| format!("--a{step}: var(--a{0}) var(--a{0});", step - 1));
    format!("--a0: {first};{}", steps.collect::<String>())
}

#[test]
fn a_substitution_has_a_longest_text() {
    // CSS Variables 1, section 3.3: too long is invalid at computed-value
    // time, so a fallback is used.
    let css = format!(
        ".a {{ {} z-index: var(--a40, 7); --b: var(--a3); }}",
        doubling("xx", 40)
    );
    assert_eq!(z_index(&css), Some(7));
    for (length, wanted) in [
        (MAX_SUBSTITUTED_BYTES - 1, None),
        (MAX_SUBSTITUTED_BYTES, Some(7)),
    ] {
        // `--long` and one more byte after it.
        let long = "x".repeat(length);
        let css = format!(
            ".a {{ --long: {long}; --more: var(--long)+; --none: ; z-index: var(--more, 7) }}"
        );
        assert_eq!(z_index(&css), wanted, "{length}");
    }
}

#[test]
fn an_element_has_a_most_text_from_substitution() {
    let filler = "x".repeat(MAX_SUBSTITUTED_BYTES - 1);
    let css = |count: usize| {
        let copies = (0..count).map(|index| format!("--b{index}: var(--long)+;"));
        let copies: String = copies.collect();
        let last = count - 1;
        format!(
            ".a {{ --long: {filler}; {copies} --kept: 3; z-index: var(--b{last}, var(--kept)) }}"
        )
    };
    assert_eq!(z_index(&css(8)), None);
    assert_eq!(z_index(&css(9)), Some(3));
}

#[test]
fn a_chain_of_references_has_any_length() {
    let count = 4_000;
    let mut css = String::from(".a { z-index: var(--a0); --z: var(--c0, 1);");
    // Each refers to the next, so none is known when it is asked for.
    for index in 0..count {
        css += &format!("--a{index}: var(--a{});", index + 1);
        css += &format!("--c{index}: var(--c{});", (index + 1) % count);
    }
    css += &format!("--a{count}: 5 }} .b {{ z-index: var(--c7, 6) }}");
    let thread = std::thread::Builder::new().stack_size(896 * 1024);
    let run = move || assert_eq!(z_index(&css), Some(5));
    thread.spawn(run).unwrap().join().unwrap();
}

#[test]
fn a_cycle_takes_only_what_is_in_it() {
    // CSS Variables 1, section 2.3.
    let cases = [
        ("--a: var(--b); --b: var(--a);", "a", 9),
        ("--a: var(--b); --b: var(--a);", "b", 9),
        ("--a: var(--b, 1); --b: var(--c); --c: var(--b);", "a", 1),
        ("--a: var(--b, 1); --b: var(--a, 2);", "a", 9),
        (
            "--a: var(--b); --b: var(--c, 3); --c: var(--d); --d: var(--c);",
            "a",
            3,
        ),
        (
            "--a: var(--n, var(--b)); --b: var(--n, var(--n, 4));",
            "a",
            4,
        ),
        ("--a: var(--b, var(--a)); --b: 5;", "a", 5),
        (
            "--a: var(--b) ; --b: var(--c) ; --c: var(--d, var(--a)); --d: var(--n);",
            "c",
            9,
        ),
    ];
    for (declarations, name, wanted) in cases {
        let css = format!(".a {{ {declarations} z-index: var(--{name}, 9) }}");
        assert_eq!(z_index(&css), Some(wanted), "{declarations}");
    }
}

#[test]
fn deep_media_conditions_do_not_match() {
    let mut engine = engine();
    for open in ["(", "not (", "((", "calc(", "(width > calc("] {
        let list = engine.match_media(&open.repeat(100_000));
        assert!(!engine.media_query_list_matches(list).unwrap(), "{open}");
    }
}

//! No text may crash or hang an app that reads it as CSS: deep nesting, a
//! few lines that stand for billions of selectors, and errors in odd places.
//! Each limit is tested on both sides. An overflowing stack aborts the test
//! binary instead of failing one test.

use div_style::media_query::parse_media_query_list;
use div_style::selector::SelectorList;
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::StyleSheet;
use div_style::{
    expand_substituted, parse_style_attribute, parse_substituted, parse_value, Shorthand,
    StyleProperty, StyleValue, UnparsedValue,
};
use std::time::{Duration, Instant};

/// Nested this deep, a recursion without a limit overflows a small stack.
const DEEP: usize = 20_000;

/// Run on a stack of 512 KiB: half of what the main thread of a Windows
/// program has, in a debug build.
fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(512 * 1024);
    thread.spawn(run).unwrap().join().unwrap();
}

/// The number of rules read, and what was reported.
fn read(css: &str) -> (usize, Vec<String>) {
    let (sheet, report) = StyleSheet::from_css(css);
    let reasons = report.items.into_iter().map(|item| item.reason);
    (sheet.rules().len(), reasons.collect())
}

fn nested(open: &str, inner: &str, close: &str, depth: usize) -> String {
    format!("{}{inner}{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn an_error_before_a_character_of_several_bytes_is_reported() {
    for selector in [
        ".a::before \u{e9}",
        ".a::before \u{a0}",
        ".a::before \u{1f600}",
        "[data-x \u{e9}]",
        "[data-x \u{1f600}]",
        "[a=b i \u{e9}]",
    ] {
        let css = format!("{selector} {{ color: red }}\n.kept {{ color: red }}");
        let (sheet, report) = StyleSheet::from_css(&css);
        assert_eq!(sheet.rules().len(), 1, "{selector}");
        assert_eq!(report.items.len(), 1, "{selector}: {report}");
        assert_eq!(report.items[0].line, 1, "{selector}");
        assert!(StyleSheet::parse(&css).is_err(), "{selector}");
    }
    // Whatever these select, the text around them is read.
    for selector in [
        "[a=\u{a0}]",
        "[\u{a0}]",
        "[a \u{a0}= b]",
        "a|\u{e9}",
        "*|\u{e9}",
        ".\u{a0}",
        ":\u{a0}",
        "::\u{e9}",
        ":is(\u{a0})",
        ":nth-child(\u{e9})",
        "a \u{a0} b,",
        "\\\u{e9}",
    ] {
        let css = format!("{selector} {{ color: red }}\n.kept {{ color: red }}");
        let (sheet, _) = StyleSheet::from_css(&css);
        let last = sheet.rules().last().map(|rule| format!("{rule:?}"));
        assert!(last.is_some_and(|rule| rule.contains("kept")), "{selector}");
        let _ = StyleSheet::parse(&css);
    }
}

// CSS Syntax 3.3: a carriage return, alone or before a newline, and a form
// feed are newlines.
#[test]
fn every_line_end_is_whitespace_in_a_supports_condition() {
    for css in [
        "@supports (display: grid)\n{ .a { color: red } }",
        "@supports (display: grid) and\n(color: red)\n{ .a { color: red } }",
        "@supports (display: grid)\nor (display:\nnothing) { .a { color: red } }",
    ] {
        for line_end in ["\n", "\r\n", "\r", "\u{c}"] {
            let css = css.replace('\n', line_end);
            assert_eq!(read(&css), (1, Vec::new()), "{css:?}");
        }
    }
}

// CSS Values 4, section 5: a value out of the supported range is the closest
// supported one.
#[test]
fn a_large_integer_is_the_largest_one() {
    for (text, wanted) in [
        ("2147483647", Some(i32::MAX)),
        ("2147483648", Some(i32::MAX)),
        ("9999999999", Some(i32::MAX)),
        ("+99999999999999999999999", Some(i32::MAX)),
        ("-2147483648", Some(i32::MIN)),
        ("-9999999999", Some(i32::MIN)),
        ("+7", Some(7)),
        ("9999999999.5", None),
        ("99999999999x", None),
        ("-", None),
        ("- 1", None),
    ] {
        let value = parse_value(StyleProperty::ZIndex, text).ok();
        assert_eq!(value, wanted.map(StyleValue::Integer), "{text}");
        let value = parse_value(StyleProperty::Order, text).ok();
        assert_eq!(value, wanted.map(StyleValue::Integer), "{text}");
    }
    for (property, large, largest) in [
        (StyleProperty::CounterReset, "a 9999999999", "a 2147483647"),
        (StyleProperty::GridColumnStart, "9999999999", "2147483647"),
        (StyleProperty::GridColumnStart, "-9999999999", "-2147483648"),
    ] {
        let value = parse_value(property, large).unwrap();
        assert_eq!(Ok(value), parse_value(property, largest), "{large}");
    }
}

#[test]
fn deep_brackets_are_invalid_everywhere() {
    on_small_stack(|| {
        let openers = [
            "(",
            "[",
            "{",
            "not (",
            "calc(",
            "calc((",
            "min(1px, ",
            "var(--a, ",
            "url(",
            "rgb(",
            "rgb(from ",
            "color-mix(in srgb, red, ",
            "light-dark(red, ",
            "linear-gradient(red, ",
            "repeat(2, ",
            "minmax(1px, ",
            "translate(",
            "drop-shadow(",
            "env(a, ",
            "selector(",
            "(width > calc(",
            "\"(",
            "([)",
            "(]",
        ];
        let properties = [
            "width",
            "color",
            "line-height",
            "z-index",
            "transform",
            "filter",
            "background",
            "background-image",
            "grid-template-columns",
            "grid-template",
            "font",
            "box-shadow",
            "clip-path",
            "border-image",
            "mask",
            "animation",
            "content",
            "transition",
            "margin",
            "font-variation-settings",
            "--custom",
        ];
        for open in openers {
            let text = open.repeat(DEEP);
            parse_media_query_list(&text);
            for at_rule in [
                "media",
                "container",
                "supports",
                "import",
                "layer",
                "property --a",
            ] {
                read(&format!("@{at_rule} {text}"));
                read(&format!("@{at_rule} {text} {{ a {{ color: red }} }}"));
            }
            for property in properties {
                parse_style_attribute(&format!("{property}: {text}"));
            }
            for property in [StyleProperty::Width, StyleProperty::Transform] {
                assert!(parse_substituted(property, &text).is_err(), "{open}");
            }
            assert!(expand_substituted(Shorthand::Background, &text).is_err());
        }
    });
}

#[test]
fn values_as_deep_as_the_limit_fit_a_small_stack() {
    on_small_stack(|| {
        for (properties, inner, open) in [
            ("width", "1px", "calc(1px + "),
            ("width", "1px", "calc(("),
            ("width", "1px", "min(1px, "),
            ("width", "1px", "var(--a, "),
            ("z-index", "1", "calc(1 + "),
            ("color background box-shadow", "red", "rgb(from "),
            (
                "color background box-shadow",
                "red",
                "color-mix(in srgb, red, ",
            ),
            ("color background box-shadow", "red", "light-dark(red, "),
            (
                "background background-image",
                "red",
                "linear-gradient(red, ",
            ),
            ("background background-image", "red", "image-set("),
            ("grid-template-columns grid-template", "1px", "repeat(2, "),
            ("grid-template-columns grid-template", "1px", "minmax(1px, "),
            ("transform filter clip-path", "1px", "translate("),
            ("--custom content font", "1px", "[({"),
        ] {
            let brackets: String = open
                .chars()
                .rev()
                .filter_map(|c| match c {
                    '(' => Some(')'),
                    '[' => Some(']'),
                    '{' => Some('}'),
                    _ => None,
                })
                .collect();
            for limit in [32, 64, 100] {
                let text = nested(open, inner, &brackets, limit / brackets.len());
                for property in properties.split(' ') {
                    parse_style_attribute(&format!("{property}: {text}"));
                    read(&format!("a {{ {property}: {text} }}"));
                    read(&format!(
                        "@supports ({property}: {text}) {{ a {{ top: 0 }} }}"
                    ));
                }
                let _ = expand_substituted(Shorthand::Background, &text);
                read(&format!("@container (width > {text}) {{ a {{ top: 0 }} }}"));
                parse_media_query_list(&format!("(width > {text})"));
            }
        }
    });
}

#[test]
fn brackets_nest_up_to_the_limit() {
    on_small_stack(|| {
        let width = |depth| {
            let text = nested("calc(", "1px + 1em", ")", depth);
            parse_value(StyleProperty::Width, &text).is_ok()
        };
        assert!(width(100));
        assert!(!width(101));
        let supports = |depth| {
            let condition = nested("(", "color: red", ")", depth);
            read(&format!("@supports {condition} {{ a {{ color: red }} }}")).0
        };
        assert_eq!((supports(100), supports(101)), (1, 0));
        let media = |depth| {
            let condition = nested("(", "min-width: 1px", ")", depth);
            parse_media_query_list(&condition).problems.len()
        };
        assert_eq!((media(100), media(101)), (0, 1));
        let fallbacks = |depth| {
            let text = nested("var(--a, ", "1px", ")", depth);
            UnparsedValue::parse(&text).is_ok()
        };
        assert!(fallbacks(64));
        assert!(!fallbacks(65));
    });
}

#[test]
fn selectors_nest_up_to_the_limit() {
    on_small_stack(|| {
        for name in ["is", "where", "not", "nth-child(1 of :is"] {
            let selector = |depth| {
                let open = format!(":{name}(");
                let close = if name.contains('(') { "))" } else { ")" };
                parse_selector_list(&nested(&open, "a", close, depth), None).is_ok()
            };
            let limit = if name.contains('(') { 16 } else { 32 };
            assert!(selector(limit), "{name}");
            assert!(!selector(limit + 1), "{name}");
            assert!(!selector(DEEP), "{name}");
        }
        for open in [
            ":is(",
            ":not(",
            ":has(",
            ":nth-child(1 of ",
            "::cue(",
            "&",
            "a ",
        ] {
            read(&format!("{} {{ color: red }}", open.repeat(DEEP)));
            read(&format!("a {{ {} {{ color: red }} }}", open.repeat(DEEP)));
        }
        // The parent's lists count where `&` stands.
        let parent = parse_selector_list(&nested(":is(", "a", ")", 31), None).unwrap();
        let parent = SelectorList::new(parent);
        assert_eq!(parent.depth(), 32);
        assert!(parse_selector_list("& b", Some(&parent)).is_ok());
        assert!(parse_selector_list("b", Some(&parent)).is_ok());
        assert!(parse_selector_list(":not(&)", Some(&parent)).is_err());
        let parent = SelectorList::new(parse_selector_list("&", Some(&parent)).unwrap());
        assert!(parse_selector_list("b", Some(&parent)).is_err());
    });
}

#[test]
fn rules_nest_up_to_the_limit() {
    on_small_stack(|| {
        for open in [
            "a {",
            "@media all {",
            "@supports (color: red) {",
            "@layer x {",
            "&:hover {",
        ] {
            let rules = |depth| read(&format!("a {{ {}", nested(open, "color: red", "}", depth))).0;
            assert_eq!((rules(32), rules(33)), (1, 0), "{open}");
            assert_eq!(rules(DEEP), 0, "{open}");
            assert_eq!(read(&open.repeat(DEEP)).0, 0, "{open}");
        }
        // What stands beside the deep rules is kept.
        let css = nested("a { color: red; ", "", "}", 40) + " b { color: red }";
        let (rules, problems) = read(&css);
        assert_eq!(rules, 34);
        // The first rule past the limit, whose selector `& a` is past the
        // limit of its own.
        assert_eq!(
            problems,
            [
                "the selector is nested too deeply",
                "the rules are nested too deeply"
            ]
        );
    });
}

#[test]
fn a_selector_shares_its_parents() {
    let twice = |depth| nested("& & {", "color: red", "}", depth);
    // 2^20 selectors for the innermost rule, and 2^31.
    assert_eq!(read(&format!("a {{ {} }}", twice(19))).0, 1);
    let (rules, problems) = read(&format!("a {{ {} }}", twice(30)));
    assert_eq!(rules, 0);
    assert_eq!(
        problems,
        ["the selectors of the nested rules stand for too many selectors"]
    );
    // Ten selectors in each of five rules, as a real sheet might have.
    let ten = |level: usize| {
        let names: Vec<_> = (0..10).map(|name| format!(".c{level}-{name}")).collect();
        format!("{} {{ color: red; ", names.join(", "))
    };
    let css: String = (0..5).map(ten).chain(["}".repeat(5)]).collect();
    assert_eq!(read(&css), (5, Vec::new()));
}

#[test]
fn a_shared_list_has_the_specificity_of_its_selectors() {
    let parent = SelectorList::new(parse_selector_list("a, .b, #c d", None).unwrap());
    let nested = parse_selector_list("& &:hover", Some(&parent)).unwrap();
    assert_eq!(nested[0].specificity().tuple(), (2, 1, 2));
    // Two `&` and `:hover`, and twice the four of the parent.
    assert_eq!((nested[0].depth(), nested[0].size()), (1, 3 + 2 * 4));
}

#[test]
fn long_flat_text_is_read_in_reasonable_time() {
    let start = Instant::now();
    let name = "a".repeat(300_000);
    read(&format!(":{name} {{ color: red }}"));
    let references = "var(--a) ".repeat(30_000);
    assert!(UnparsedValue::parse(&references).is_ok());
    // A sheet on one line, with an error every few bytes.
    let text = "colour:red;".repeat(100_000);
    let error = |start| div_style::stylesheet_parser::SheetError {
        message: String::new(),
        source: start..start + 6,
        unsupported: false,
    };
    let errors = (0..100_000).map(|index| error(index * 11)).collect();
    let report = div_style::sheet_report(&text, errors);
    assert_eq!(report.items[99_999].column, 99_999 * 11 + 1);
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn errors_have_their_line_and_column() {
    let css = "\u{e9} {}\n@unknown x;\n\n  a { colour: red; \u{e9}: 1; colour: blue }\n\
               b { color: red }\n  c { d: e }";
    let (_, report) = StyleSheet::from_css(css);
    let places: Vec<_> = report
        .items
        .iter()
        .map(|item| (item.line, item.column))
        .collect();
    for (item, (line, column)) in report.items.iter().zip(&places) {
        let text = css.lines().nth(line - 1).unwrap();
        let text: String = text.chars().skip(column - 1).collect();
        assert!(
            text.trim_start().starts_with(&item.text),
            "{item}: `{}`",
            item.text
        );
    }
    assert_eq!(places, [(2, 1), (4, 7), (4, 20), (4, 26), (6, 7)]);
}

//! The numbers in the examples and algorithms of CSS Counter Styles Level 3.

use super::*;

fn rule(prelude: &str, descriptors: &[(&str, &str)]) -> CounterStyleRule {
    CounterStyleRule::from_descriptors(prelude, descriptors).unwrap()
}

fn predefined(name: &str, value: i32) -> String {
    CounterStyles::default().representation(name, value)
}

#[test]
fn numeric_styles_write_their_own_digits() {
    for (name, text) in [
        ("arabic-indic", "١٠٢"),
        ("persian", "۱۰۲"),
        ("devanagari", "१०२"),
        ("bengali", "১০২"),
        ("gurmukhi", "੧੦੨"),
        ("gujarati", "૧૦૨"),
        ("oriya", "୧୦୨"),
        ("tamil", "௧௦௨"),
        ("telugu", "౧౦౨"),
        ("kannada", "೧೦೨"),
        ("malayalam", "൧൦൨"),
        ("thai", "๑๐๒"),
        ("lao", "໑໐໒"),
        ("tibetan", "༡༠༢"),
        ("myanmar", "၁၀၂"),
        ("khmer", "១០២"),
        ("cambodian", "១០២"),
        ("mongolian", "᠑᠐᠒"),
        ("cjk-decimal", "一〇二"),
    ] {
        assert_eq!(predefined(name, 102), text, "{name}");
    }
    assert_eq!(predefined("thai", -7), "-๗");
    // Below its range `cjk-decimal` falls back to `decimal`.
    assert_eq!(predefined("cjk-decimal", -7), "-7");
}

#[test]
fn a_pad_counts_the_sign() {
    // Section 3.6: the width includes the negative sign.
    assert_eq!(predefined("decimal-leading-zero", 7), "07");
    assert_eq!(predefined("decimal-leading-zero", -7), "-7");
    let styles = CounterStyles::new([&rule(
        "wide",
        &[("system", "extends decimal"), ("pad", "3 '0'")],
    )]);
    for (value, text) in [
        (1, "001"),
        (20, "020"),
        (300, "300"),
        (4000, "4000"),
        (-5, "-05"),
    ] {
        assert_eq!(styles.representation("wide", value), text);
    }
}

#[test]
fn alphabets_have_no_zero() {
    assert_eq!(predefined("lower-alpha", 27), "aa");
    assert_eq!(predefined("upper-latin", 52), "AZ");
    assert_eq!(predefined("lower-greek", 24), "ω");
    assert_eq!(predefined("lower-greek", 25), "αα");
    assert_eq!(predefined("hiragana", 48), "ん");
    assert_eq!(predefined("hiragana", 49), "ああ");
    assert_eq!(predefined("katakana-iroha", 47), "ス");
    assert_eq!(predefined("katakana-iroha", 48), "イイ");
    assert_eq!(predefined("lower-alpha", 0), "0");
    assert_eq!(predefined("lower-alpha", -3), "-3");
}

#[test]
fn additive_alphabets() {
    assert_eq!(predefined("upper-roman", 1994), "MCMXCIV");
    assert_eq!(predefined("lower-roman", 3999), "mmmcmxcix");
    assert_eq!(predefined("lower-roman", 4000), "4000");
    assert_eq!(predefined("armenian", 9999), "ՔՋՂԹ");
    assert_eq!(predefined("lower-armenian", 1), "ա");
    assert_eq!(predefined("armenian", 10000), "Ա\u{302}");
    assert_eq!(predefined("georgian", 19999), "ჵჰშჟთ");
    assert_eq!(predefined("georgian", 60), "ჲ");
    for (value, text) in [
        (15, "טו"),
        (16, "טז"),
        (17, "יז"),
        (115, "קטו"),
        (999, "תתקצט"),
        (1000, "א׳"),
        (10000, "י׳"),
        (10999, "י׳תתקצט"),
        // Above the table of the specification, as Chromium writes them.
        (0, "אפס"),
        (11000, "יא׳"),
        (15016, "טו׳טז"),
        (999_999, "תתקצט׳תתקצט"),
        (1_000_000, "1000000"),
    ] {
        assert_eq!(predefined("hebrew", value), text, "{value}");
    }
}

#[test]
fn place_values() {
    for (name, value, text) in [
        ("simp-chinese-informal", 0, "零"),
        ("simp-chinese-informal", 10, "十"),
        ("simp-chinese-informal", 11, "十一"),
        ("simp-chinese-informal", 20, "二十"),
        ("simp-chinese-informal", 110, "一百一十"),
        ("simp-chinese-informal", 101, "一百零一"),
        ("simp-chinese-informal", 1001, "一千零一"),
        ("simp-chinese-informal", 1010, "一千零一十"),
        ("simp-chinese-formal", 11, "壹拾壹"),
        ("simp-chinese-formal", -6, "负陆"),
        ("trad-chinese-formal", 6000, "陸仟"),
        ("trad-chinese-informal", -11, "負十一"),
        ("cjk-ideographic", 12, "十二"),
        ("japanese-informal", 0, "〇"),
        ("japanese-informal", 1111, "千百十一"),
        ("japanese-informal", 101, "百一"),
        ("japanese-formal", 1110, "壱阡壱百壱拾"),
        ("japanese-formal", -2, "マイナス弐"),
        ("korean-hangul-formal", 1111, "일천일백일십일"),
        ("korean-hangul-formal", -1, "마이너스 일"),
        ("korean-hanja-informal", 1111, "千百十一"),
        ("korean-hanja-formal", 2345, "貳仟參百四拾五"),
        ("trad-chinese-informal", 110_000, "十一萬"),
        ("korean-hanja-informal", 110_000, "十萬"),
        // Out of their range they fall back to `cjk-decimal`.
        ("japanese-informal", 10000, "一〇〇〇〇"),
        ("japanese-informal", -10000, "-10000"),
    ] {
        assert_eq!(predefined(name, value), text, "{name} {value}");
    }
}

#[test]
fn ethiopic_numbers() {
    // The two examples of section 7.2, and what its steps give for others.
    for (value, text) in [
        (1, "፩"),
        (10, "፲"),
        (11, "፲፩"),
        (100, "፻"),
        (200, "፪፻"),
        (10000, "፼"),
        (78010092, "፸፰፻፩፼፺፪"),
        (0, "0"),
    ] {
        assert_eq!(predefined("ethiopic-numeric", value), text, "{value}");
    }
    assert_eq!(ethiopic(780100000092), "፸፰፻፩፼፼፺፪");
}

#[test]
fn fixed_lists_fall_back() {
    assert_eq!(predefined("cjk-heavenly-stem", 10), "癸");
    assert_eq!(predefined("cjk-heavenly-stem", 11), "一一");
    assert_eq!(predefined("cjk-earthly-branch", 12), "亥");
}

#[test]
fn markers_have_the_styles_prefix_and_suffix() {
    let styles = CounterStyles::default();
    assert_eq!(styles.marker("decimal", 3), "3. ");
    assert_eq!(styles.marker("hiragana", 1), "あ、");
    assert_eq!(styles.marker("korean-hangul-formal", 2), "이, ");
    assert_eq!(styles.marker("ethiopic-numeric", 2), "፪/ ");
    assert_eq!(styles.marker("disc", 5), "\u{2022} ");
    // A name nobody defined counts as `decimal`.
    assert_eq!(styles.marker("nothing", 4), "4. ");
}

#[test]
fn systems_of_authored_styles() {
    let rules = [
        rule("cyc", &[("system", "cyclic"), ("symbols", "a b c")]),
        rule("fix", &[("system", "fixed 3"), ("symbols", "A B C")]),
        // `symbolic` is the initial system.
        rule("sym", &[("symbols", "'*' '\\2020'"), ("suffix", "' '")]),
        rule("alp", &[("system", "alphabetic"), ("symbols", "a b")]),
        rule(
            "num",
            &[
                ("system", "numeric"),
                ("symbols", "'0' '1'"),
                ("negative", "'(' ')'"),
            ],
        ),
        rule(
            "add",
            &[
                ("system", "additive"),
                ("additive-symbols", "10 X, V 5, 1 I"),
                ("range", "1 12, 20 infinite"),
            ],
        ),
    ];
    let styles = CounterStyles::new(&rules);
    for (name, value, text) in [
        ("cyc", 0, "c"),
        ("cyc", 1, "a"),
        ("cyc", 5, "b"),
        ("cyc", -1, "b"),
        ("fix", 3, "A"),
        ("fix", 5, "C"),
        ("fix", 6, "6"),
        ("sym", 1, "*"),
        ("sym", 4, "††"),
        ("sym", 0, "0"),
        ("alp", 3, "aa"),
        ("alp", 6, "bb"),
        ("num", 5, "101"),
        ("num", -2, "(10)"),
        ("add", 12, "XII"),
        ("add", 13, "13"),
        ("add", 26, "XXVI"),
    ] {
        assert_eq!(styles.representation(name, value), text, "{name} {value}");
    }
    assert_eq!(styles.marker("sym", 3), "** ");
}

#[test]
fn styles_extend_and_fall_back() {
    let rules = [
        rule("a", &[("system", "extends b"), ("suffix", "'a'")]),
        rule("b", &[("system", "extends c"), ("suffix", "'b'")]),
        rule("c", &[("system", "extends b"), ("prefix", "'c'")]),
        rule(
            "box",
            &[("system", "extends UPPER-roman"), ("prefix", "'['")],
        ),
        rule("lost", &[("system", "extends nothing"), ("suffix", "'!'")]),
        rule(
            "one",
            &[("system", "fixed"), ("symbols", "x"), ("fallback", "two")],
        ),
        rule(
            "two",
            &[("system", "fixed 2"), ("symbols", "y"), ("fallback", "one")],
        ),
        // A predefined name can be defined again.
        rule(
            "lower-alpha",
            &[("system", "extends decimal"), ("suffix", "')'")],
        ),
    ];
    let styles = CounterStyles::new(&rules);
    // `b` and `c` form a circle: each extends `decimal`. `a` extends `b`.
    assert_eq!(styles.marker("b", 2), "2b");
    assert_eq!(styles.marker("c", 2), "c2. ");
    assert_eq!(styles.marker("a", 2), "2a");
    assert_eq!(styles.marker("box", 4), "[IV. ");
    assert_eq!(styles.marker("lost", 4), "4!");
    assert_eq!(styles.representation("one", 2), "y");
    assert_eq!(styles.representation("one", 3), "3");
    assert_eq!(styles.marker("lower-alpha", 1), "1)");
    assert!(styles.is_authored("lower-alpha") && !styles.is_authored("upper-alpha"));
}

#[test]
fn the_last_rule_of_a_name_counts() {
    let first = rule("x", &[("symbols", "a")]);
    let last = rule("x", &[("symbols", "b")]);
    assert_eq!(
        CounterStyles::new([&first, &last]).representation("x", 1),
        "b"
    );
}

#[test]
fn long_texts_are_left_to_the_fallback() {
    let styles = CounterStyles::new([&rule("x", &[("symbols", "a")])]);
    assert_eq!(styles.representation("x", 60), "a".repeat(60));
    assert_eq!(styles.representation("x", i32::MAX), i32::MAX.to_string());
}

#[test]
fn rules_that_are_not_valid() {
    for prelude in ["none", "decimal", "DISC", "inherit", "a b", "'a'", ""] {
        assert!(CounterStyleRule::new(prelude).is_err(), "{prelude}");
    }
    for descriptors in [
        &[][..],
        &[("system", "alphabetic"), ("symbols", "a")],
        &[("system", "numeric"), ("symbols", "a")],
        &[("system", "additive"), ("symbols", "a b")],
        &[("system", "extends decimal"), ("symbols", "a b")],
        &[("system", "additive"), ("additive-symbols", "1 a, 1 b")],
        &[("symbols", "a"), ("range", "5 1")],
        &[("symbols", "a"), ("pad", "-1 '0'")],
        &[("symbols", "a"), ("fallback", "none")],
        &[("symbols", "url(a.png)")],
        &[("symbols", "a"), ("colour", "red")],
    ] {
        assert!(
            CounterStyleRule::from_descriptors("x", descriptors).is_err(),
            "{descriptors:?}"
        );
    }
}

#[test]
fn alphabets_leave_zero_to_the_fallback_whatever_the_range() {
    let rules = ["alphabetic", "symbolic"].map(|system| {
        rule(
            system,
            &[
                ("system", system),
                ("symbols", "a b"),
                ("range", "infinite infinite"),
            ],
        )
    });
    let styles = CounterStyles::new(&rules);
    for name in ["alphabetic", "symbolic"] {
        assert_eq!(styles.representation(name, 0), "0", "{name}");
        assert_eq!(styles.representation(name, -1), "-a", "{name}");
    }
}

#[test]
fn a_long_chain_of_styles_is_settled_once() {
    // Each extends the next, and the last one an earlier one. Settling every
    // style from its own end would take minutes.
    let count = 5000;
    let rules: Vec<CounterStyleRule> = (0..count)
        .map(|index| {
            let next = if index + 1 < count {
                index + 1
            } else {
                count - 2
            };
            let system = format!("extends s{next}");
            let mut descriptors = vec![("system", system.as_str())];
            if index == count - 3 {
                descriptors.push(("prefix", "'p'"));
            }
            if index == count - 1 {
                descriptors.push(("suffix", "'s'"));
            }
            rule(&format!("s{index}"), &descriptors)
        })
        .collect();
    let styles = CounterStyles::new(&rules);
    // The last two are a circle, so each of them extends `decimal`.
    assert_eq!(styles.marker("s0", 7), "p7. ");
    assert_eq!(styles.marker(&format!("s{}", count - 2), 7), "7. ");
    assert_eq!(styles.marker(&format!("s{}", count - 1), 7), "7s");
}

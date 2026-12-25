//! The texts are our own; the numbers name the CommonMark 0.31 section whose
//! rule gives the page.

use crate::view::{page, to_html};

fn html(source: &str) -> String {
    to_html(&page(source).views).replace('\n', "")
}

#[track_caller]
fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(html(source), *expected, "{source:?}");
    }
}

#[test]
fn leaf_blocks() {
    check(&[
        // 4.1 thematic breaks
        ("***", "<hr>"),
        (" - - -", "<hr>"),
        ("--", "<p>--</p>"),
        // 4.2 ATX headings
        ("## a *b* ##", "<h2 id=\"a-b\">a <em>b</em></h2>"),
        ("#a", "<p>#a</p>"),
        ("####### a", "<p>####### a</p>"),
        ("# a#", "<h1 id=\"a\">a#</h1>"),
        // 4.3 setext headings
        ("a\nb\n===", "<h1 id=\"a-b\">ab</h1>"),
        ("a\n---", "<h2 id=\"a\">a</h2>"),
        // 4.4 indented code
        ("    a\n\n      b\n", "<pre><code>a  b</code></pre>"),
        ("a\n    b", "<p>ab</p>"),
        // 4.5 fenced code
        (
            "~~~~ x\n~~~\n<\n~~~~",
            "<pre><code class=\"language-x\">~~~&lt;</code></pre>",
        ),
        ("```\na", "<pre><code>a</code></pre>"),
        // 4.7 definitions
        (
            "[A b]: <u v> 't'\n\n[a  B]",
            "<p><a href=\"u v\" title=\"t\">a  B</a></p>",
        ),
        ("[x]: /1\n[x]: /2\n\n[y][x]", "<p><a href=\"/1\">y</a></p>"),
    ]);
}

#[test]
fn containers() {
    check(&[
        // 5.1 block quotes, with a lazy line
        ("> a\nb\n\nc", "<blockquote><p>ab</p></blockquote><p>c</p>"),
        (
            "> - a\n> - b",
            "<blockquote><ul><li>a</li><li>b</li></ul></blockquote>",
        ),
        // 5.2 list items: the content's column decides
        ("- a\n\n  b", "<ul><li><p>a</p><p>b</p></li></ul>"),
        ("- a\n\n b", "<ul><li>a</li></ul><p>b</p>"),
        ("1. a\n   - b", "<ol><li>a<ul><li>b</li></ul></li></ol>"),
        ("a\n2. b", "<p>a2. b</p>"),
        ("a\n1. b", "<p>a</p><ol><li>b</li></ol>"),
        // 5.3 lists: another mark starts another list
        ("- a\n+ b", "<ul><li>a</li></ul><ul><li>b</li></ul>"),
        ("7. a\n8. b", "<ol start=\"7\"><li>a</li><li>b</li></ol>"),
        ("- a\n\n- b", "<ul><li><p>a</p></li><li><p>b</p></li></ul>"),
    ]);
}

#[test]
fn inlines() {
    check(&[
        // 2.4 and 2.5 escapes and references
        (
            "\\*a\\* \\q &amp; &#65; &nope;",
            "<p>*a* \\q &amp; A &amp;nope;</p>",
        ),
        // 6.1 code spans
        ("`` a`b `` ` `", "<p><code>a`b</code> <code> </code></p>"),
        ("*a `*` b*", "<p><em>a <code>*</code> b</em></p>"),
        // 6.2 emphasis
        ("***a***", "<p><em><strong>a</strong></em></p>"),
        ("**a*", "<p>*<em>a</em></p>"),
        ("a_b_c a*b*c", "<p>a_b_c a<em>b</em>c</p>"),
        ("* a*", "<ul><li>a*</li></ul>"),
        ("**a **b", "<p>**a **b</p>"),
        ("*a **b* c**", "<p><em>a <em><em>b</em> c</em></em></p>"),
        // 6.3 links and 6.4 images
        (
            "[a](/b \"c\") [d](<e f>)",
            "<p><a href=\"/b\" title=\"c\">a</a> <a href=\"e f\">d</a></p>",
        ),
        ("[a [b](c)](d)", "<p>[a <a href=\"c\">b</a>](d)</p>"),
        ("![a *b*](c)", "<p><img src=\"c\" alt=\"a b\"></p>"),
        ("[a](b(c)d)", "<p><a href=\"b(c)d\">a</a></p>"),
        // 6.5 autolinks
        (
            "<https://a.b/?c&d>",
            "<p><a href=\"https://a.b/?c&amp;d\">https://a.b/?c&amp;d</a></p>",
        ),
        ("<a@b.cd>", "<p><a href=\"mailto:a@b.cd\">a@b.cd</a></p>"),
        // 6.7 and 6.8 line breaks
        ("a  \nb\\\nc\nd", "<p>a<br>b<br>cd</p>"),
    ]);
}

/// As GitHub shows them.
#[test]
fn extensions() {
    check(&[
        (
            "a|b\n-|:-:\n1|`x\\|y`\n2",
            "<table><thead><tr><th>a</th><th align=\"center\">b</th></tr></thead><tbody>\
             <tr><td>1</td><td align=\"center\"><code>x|y</code></td></tr>\
             <tr><td>2</td><td align=\"center\"></td></tr></tbody></table>",
        ),
        ("a|b\n-", "<h2 id=\"ab\">a|b</h2>"),
        ("~~a~~ b", "<p><del>a</del> b</p>"),
        (
            "see https://a.bc/d.",
            "<p>see <a href=\"https://a.bc/d\">https://a.bc/d</a>.</p>",
        ),
        (
            "- [x] a",
            "<ul class=\"tasks\"><li class=\"task\"><input type=\"checkbox\" disabled=\"\" \
             checked=\"\">a</li></ul>",
        ),
        (
            "> [!WARNING]\n> a",
            "<div class=\"alert warning\"><p class=\"alert-title\">Warning</p><p>a</p></div>",
        ),
    ]);
    let notes = html("a[^n]\n\n[^n]: b");
    assert!(
        notes.starts_with("<p>a<sup class=\"footnote\"><a href=\"#fn-1\""),
        "{notes}"
    );
    assert!(notes.contains("<li id=\"fn-1\"><p>b"), "{notes}");
}

/// Raw HTML cannot run or load anything.
#[test]
fn html_is_kept_to_a_safe_part() {
    check(&[
        ("a <kbd onclick=\"x\">b</kbd>", "<p>a <kbd>b</kbd></p>"),
        ("<script>\nalert(1)\n</script>\n\nb", "<p>b</p>"),
        (
            "<div align=\"center\">\n\n*a*\n\n</div>",
            "<div align=\"center\"><p><em>a</em></p></div>",
        ),
    ]);
}

/// Every text gives a page, also deep and broken ones, in reasonable time.
#[test]
fn hostile_texts_end() {
    let started = std::time::Instant::now();
    for text in [
        "> ".repeat(5000) + "a",
        "*a ".repeat(5000),
        "[".repeat(20_000),
        "![[](".repeat(5000),
        "`a``b".repeat(3000),
        "<".repeat(5000),
        "- ".repeat(5000),
        "|a".repeat(2000) + "\n" + &"|-".repeat(2000),
        "\u{0}\u{feff}\t\u{a0}é&#0;&#x110000;".to_owned(),
    ] {
        page(&text);
    }
    assert!(started.elapsed().as_secs() < 20);
}

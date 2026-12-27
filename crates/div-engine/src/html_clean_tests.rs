use super::{clean_html, parse_clean_html};

/// Asserts what is left of each piece of HTML.
fn cleans(cases: &[(&str, &str)]) {
    for (html, clean) in cases {
        assert_eq!(clean_html(html), *clean, "{html}");
        assert_eq!(clean_html(clean), *clean, "{html}: a second time");
    }
}

#[test]
fn formatting_structure_and_links_stay() {
    let html =
        "<h2 id=\"t\" class=\"a b\">x</h2><p dir=\"rtl\" lang=\"he\">a <b>b</b> <i>c</i></p>\
        <ul><li>a</li></ul><table><tbody><tr><td colspan=\"2\">a</td></tr></tbody></table>\
        <a href=\"https://example.com/?a=1&amp;b=2\" title=\"t\">l</a><hr><pre>a\nb</pre>";
    assert_eq!(clean_html(html), html);
}

#[test]
fn scripts_go_in_every_spelling() {
    cleans(&[
        ("a<script>x()</script>b", "ab"),
        ("a<ScRiPt src=https://e.test/x.js></sCrIpT >b", "ab"),
        ("a<script>x()", "a"),
        ("a<script><!--<script></script>x()</script>b", "ab"),
        (
            "<noscript><p title=\"</noscript><img src=x onerror=x()>\"></noscript>",
            "",
        ),
        ("a<svg><script>x()</script><text>b</text></svg>", "a"),
        // A paragraph ends the drawing and is the page's again.
        ("a<svg><script>x()</script><p>b</p></svg>", "a<p>b</p>"),
        ("<svg onload=x()>a</svg>b", "b"),
        ("<math href=\"javascript:x()\">a</math>b", "b"),
        ("<template><script>x()</script></template>b", "b"),
        ("<iframe srcdoc=\"<script>x()</script>\"></iframe>b", "b"),
        ("<xmp></xmp><b>a</b>", "<xmp></xmp><b>a</b>"),
    ]);
}

#[test]
fn event_attributes_go() {
    cleans(&[
        ("<b onclick=x()>a</b>", "<b>a</b>"),
        ("<b ONMOUSEOVER='x()' title=t>a</b>", "<b title=\"t\">a</b>"),
        ("<b/onclick=x()>a</b>", "<b>a</b>"),
        ("<b title='a'onclick=x()>a</b>", "<b title=\"a\">a</b>"),
        ("<b onanythingnew=x()>a</b>", "<b>a</b>"),
        (
            "<details ontoggle=x() open>a</details>",
            "<details open=\"\">a</details>",
        ),
        (
            "<input autofocus onfocus=x() value=v>",
            "<input value=\"v\">",
        ),
    ]);
}

#[test]
fn links_that_run_a_script_lose_their_address() {
    for href in [
        "javascript:x()",
        "JaVaScRiPt:x()",
        " javascript:x()",
        "\u{1}javascript:x()",
        "java\tscript:x()",
        "java&#10;script:x()",
        "&#106;avascript:x()",
        "javascript&colon;x()",
        "vbscript:x()",
        "data:text/html,<b>",
        "file:///etc/passwd",
        "blob:https://e.test/1",
    ] {
        assert_eq!(
            clean_html(&format!("<a href=\"{href}\">a</a>")),
            "<a>a</a>",
            "{href}"
        );
    }
    cleans(&[
        ("<a href=\"#a\">a</a>", "<a href=\"#a\">a</a>"),
        ("<a href=\"/a:b\">a</a>", "<a href=\"/a:b\">a</a>"),
        (
            "<a href=\"mailto:a@e.test\">a</a>",
            "<a href=\"mailto:a@e.test\">a</a>",
        ),
        (
            "<a href=\"https://e.test/\" ping=\"https://e.test/p\">a</a>",
            "<a href=\"https://e.test/\">a</a>",
        ),
    ]);
}

#[test]
fn nothing_loads() {
    cleans(&[
        ("a<img src=\"https://e.test/a.png\">b", "ab"),
        (
            "<img src=\"https://e.test/a.png\" alt=\"x\" width=\"5\">",
            "<img alt=\"x\" width=\"5\">",
        ),
        (
            "<img srcset=\"https://e.test/a.png 2x\" src=\"data:image/png;base64,AA==\">",
            "<img src=\"data:image/png;base64,AA==\">",
        ),
        (
            "<img src=\"data:image/svg+xml,<svg/>\" alt=\"x\">",
            "<img alt=\"x\">",
        ),
        (
            "<img src=\"file:///C:/a.png\" alt=\"x\">",
            "<img alt=\"x\">",
        ),
        (
            "<picture><source srcset=x><img src=x alt=a></picture>",
            "<img alt=\"a\">",
        ),
        (
            "<video src=x poster=y>v</video><audio src=x></audio><embed src=x>a",
            "a",
        ),
        ("<object data=x>a</object>", "a"),
        (
            "<link rel=stylesheet href=x><style>@import 'x'</style><base href=x>a",
            "a",
        ),
        (
            "<meta http-equiv=refresh content='0;url=https://e.test/'>a",
            "a",
        ),
        (
            "<table background=x><tr><td background=x>a</table>",
            "<table><tbody><tr><td>a</td></tr></tbody></table>",
        ),
        (
            "<form action=x><input formaction=x type=submit>a</form>",
            "<input type=\"submit\">a",
        ),
        (
            "<p style=\"background: url(https://e.test/a)\">a</p>",
            "<p>a</p>",
        ),
        (
            "<p style=\"color: red; background-image: URL('x'); margin: 0\">a</p>",
            "<p style=\"color: red; margin: 0;\">a</p>",
        ),
        (
            "<p style=\"background: u\\72l(x); color: red\">a</p>",
            "<p style=\"color: red;\">a</p>",
        ),
        ("<p style=\"background: u\\000072 l(x)\">a</p>", "<p>a</p>"),
        (
            "<p style=\"background: image-set('x' 1x)\">a</p>",
            "<p>a</p>",
        ),
        ("<p style=\"width: exp/**/ression(x())\">a</p>", "<p>a</p>"),
        ("<p style=\"list-style: url(x\">a</p>", "<p>a</p>"),
        (
            "<p style=\"content: 'a;b'; color: red\">a</p>",
            "<p style=\"content: 'a;b'; color: red;\">a</p>",
        ),
        (
            "<p style=\"mso-a: b; color: red\">a<o:p> </o:p></p>",
            "<p style=\"color: red;\">a </p>",
        ),
    ]);
}

#[test]
fn only_the_marked_fragment_stays() {
    let mark = |html: &str| {
        html.replace('[', "<!--StartFragment-->")
            .replace(']', "<!--EndFragment-->")
    };
    for (html, clean) in [
        ("<html><body>\r\n[a<b>b</b>]\r\n</body></html>", "a<b>b</b>"),
        ("<p>no<b>[a]</b>no</p>", "<b>a</b>"),
        (
            "<ul>[<li>a</li><li>b</li>]</ul>",
            "<ul><li>a</li><li>b</li></ul>",
        ),
        ("<ol><li>no</li>[<li>a</li>]</ol>", "<ol><li>a</li></ol>"),
        (
            "<table><tr>[<td>a</td>]</tr></table>",
            "<table><tbody><tr><td>a</td></tr></tbody></table>",
        ),
        ("<div><p>[a</p><p>b]c</p></div>", "a<p>b</p>"),
        ("a]b", "ab"),
        ("a]b[c", "c"),
        ("[a<script>x()</script>", "a"),
    ] {
        assert_eq!(clean_html(&mark(html)), clean, "{html}");
    }
}

#[test]
fn any_text_is_read_without_a_panic() {
    // Every start of a hard page, and it nested deeper than a stack holds.
    let page =
        "<!DOCTYPE x><p a='&amp;'\u{e9}=\"\u{1f600}\"><!--\u{e9}--><b><table><i>\u{65e5}</b>\
        <tr><td></i><script>\u{e9}</script>&#x1f600;&notit;<a/></p><style>\u{e9}\\\u{e9}</style>";
    for end in (0..=page.len()).filter(|end| page.is_char_boundary(*end)) {
        let clean = clean_html(&page[..end]);
        assert_eq!(clean_html(&clean), clean, "{end}");
    }
    for tag in ["b", "div", "table", "p", "ul", "li", "a"] {
        let deep = format!("<{tag}>").repeat(20_000) + "x";
        let nodes = parse_clean_html(&deep);
        let text: String = nodes.iter().map(super::HtmlNode::text_content).collect();
        assert_eq!(text, "x", "{tag}");
    }
}

use super::{clean_html, html_of, parse_clean_html, HtmlNode};
use crate::html_paste::arrange_for_paste;
use std::sync::mpsc;
use std::time::Duration;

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
        ("<xmp></xmp><b>a</b>", "<pre></pre><b>a</b>"),
        // No text of the result is markup in another place of a page.
        (
            "<select><xmp></select><b onclick=x()></xmp></select>",
            "<select><pre>&lt;/select&gt;&lt;b onclick=x()&gt;</pre></select>",
        ),
        (
            "<plaintext><script>x()</script>",
            "<pre>&lt;script&gt;x()&lt;/script&gt;</pre>",
        ),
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
        (
            "<b data-divui-focused='' data-x=1>a</b>",
            "<b data-x=\"1\">a</b>",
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
        // The mark in the string starts no comment, and CR LF is one space.
        ("<p style=\"list-style: '/*' url(x)\">a</p>", "<p>a</p>"),
        (
            "<p style=\"background: u\\72&#13;&#10;l(x)\">a</p>",
            "<p>a</p>",
        ),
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
        let text: String = nodes.iter().map(HtmlNode::text_content).collect();
        assert_eq!(text, "x", "{tag}");
    }
}

/// Runs `work` and fails when it takes far longer than its input explains.
fn ends(name: &str, work: impl FnOnce() + Send + 'static) {
    let (done, ended) = mpsc::channel();
    std::thread::spawn(move || {
        work();
        let _ = done.send(());
    });
    assert!(
        ended.recv_timeout(Duration::from_secs(60)).is_ok(),
        "{name}: failed, or not done after a minute"
    );
}

#[test]
fn the_time_grows_with_the_length_only() {
    ends("comments", || {
        assert_eq!(clean_html(&("<!--a-->".repeat(150_000) + "x")), "x");
    });
    ends("attributes", || {
        let many: String = (0..200_000).map(|at| format!(" a{at}")).collect();
        let nodes = parse_clean_html(&format!("<b{many} a0=1>x</b>"));
        assert_eq!(nodes[0].attribute("a0"), Some(""));
    });
    ends("formats", || {
        let many: String = (0..40_000).map(|at| format!("<b a={at}>")).collect();
        let nodes = parse_clean_html(&(many + "x"));
        assert_eq!(nodes[0].text_content(), "x");
    });
}

#[test]
fn copied_formatting_has_a_limit_and_the_text_has_none() {
    let formats: String = (0..1000).map(|at| format!("<b a={at}>")).collect();
    let long = format!("<b title={}>", "x".repeat(50_000));
    for html in [
        format!("<p>{formats}{}", "<p>x".repeat(3000)),
        format!("{long}{}", "<p>x</p>".repeat(3000)),
        format!("{long}{}", "x<br>".repeat(3000)),
        format!("{long}{}", "<p>x</b>".repeat(3000)),
        format!("{}{}", "<b>".repeat(190), "<p>x</p>".repeat(3000)),
    ] {
        let nodes = arrange_for_paste(parse_clean_html(&html)).nodes;
        let text: String = nodes.iter().map(HtmlNode::text_content).collect();
        assert_eq!(text, "x".repeat(3000));
        let length = html_of(&nodes).len();
        assert!(length < 9 << 20, "{length} bytes from {}", html.len());
    }
    // A wrapper around all of a long page is on each of its paragraphs.
    let page = format!("<b id=page>{}</b>", "<p>x</p>".repeat(10_000));
    assert_eq!(
        html_of(&arrange_for_paste(parse_clean_html(&page)).nodes),
        "<p><b id=\"page\">x</b></p>".repeat(10_000)
    );
}

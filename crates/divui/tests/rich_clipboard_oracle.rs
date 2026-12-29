//! Formatted text on the clipboard against pinned Chromium 147:
//! `tests/fidelity/fixtures/rich-clipboard-v1`, which
//! `tools/qualification/capture_rich_clipboard_oracle.py` records.
//!
//! Div is compared after two rewritings that change nothing on the screen:
//! the declarations of a `style` attribute are sorted, and for the cases in
//! `STYLED` the styles of nested `span` and `b` elements are put on the text
//! they give it to. `OTHER` lists what Div does differently, and why.

use div::clipboard::ClipboardContent;
use div::prelude::*;
use div::{KeyEventType, Modifiers, StylePreset};
use div_engine::{html_of, parse_html, HtmlNode};
use div_style::stylesheet::StyleSheet;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const COPY: &str =
    include_str!("../../../tests/fidelity/fixtures/rich-clipboard-v1/copy-linux.json");
const EVENTS: &str =
    include_str!("../../../tests/fidelity/fixtures/rich-clipboard-v1/events-linux.json");
const PASTE: &str =
    include_str!("../../../tests/fidelity/fixtures/rich-clipboard-v1/paste-linux.json");
#[cfg(feature = "testing")]
const DROP: &str =
    include_str!("../../../tests/fidelity/fixtures/rich-clipboard-v1/drop-linux.json");

fn cases(oracle: &str) -> serde_json::Map<String, Value> {
    let mut oracle: Value = serde_json::from_str(oracle).unwrap();
    match oracle["cases"].take() {
        Value::Object(cases) => cases,
        other => panic!("no cases in {other}"),
    }
}

fn document(css: &str) -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::from_css(css).0)
        .unwrap();
    document
}

/// Put nodes recorded as `[name, attributes, children]` or text in `parent`.
fn append(document: &Document, parent: &Element, nodes: &Value) {
    for node in nodes.as_array().unwrap() {
        if let Some(text) = node.as_str() {
            parent.append_text_node(text).unwrap();
            continue;
        }
        let element = Element::create(document, node[0].as_str().unwrap()).unwrap();
        for (name, value) in node[1].as_object().unwrap() {
            // An event attribute is no attribute of Div's.
            let _ = element.set_attribute(name, value.as_str().unwrap());
        }
        parent.append_child(&element).unwrap();
        append(document, &element, &node[2]);
    }
}

/// The same from HTML.
fn append_html(document: &Document, parent: &Element, nodes: &[HtmlNode]) {
    for node in nodes {
        let HtmlNode::Element {
            name,
            attributes,
            children,
        } = node
        else {
            parent.append_text_node(&node.text_content()).unwrap();
            continue;
        };
        let element = Element::create(document, name).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        parent.append_child(&element).unwrap();
        append_html(document, &element, children);
    }
}

fn node_at(root: &Element, path: &Value) -> Node {
    let mut node: Node = root.clone().into();
    for index in path.as_array().unwrap() {
        node = node.child_nodes().unwrap()[index.as_u64().unwrap() as usize].clone();
    }
    node
}

/// Select what `[path, offset]` or `[path, offset, path, offset]` says. The
/// recorded offsets count UTF-16 units.
fn select(document: &Document, root: &Element, ends: &Value) {
    let ends = ends.as_array().unwrap();
    let point = |at: usize| {
        let node = node_at(root, &ends[at]);
        let units = ends[at + 1].as_u64().unwrap() as usize;
        let offset = node.as_text().map_or(units, |text| {
            let data = text.data().unwrap();
            let ends = data.char_indices().map(|(at, _)| at).chain([data.len()]);
            ends.into_iter()
                .find(|&at| data[..at].encode_utf16().count() == units)
                .unwrap()
        });
        (node, offset)
    };
    let (anchor, from) = point(0);
    let (focus, to) = if ends.len() > 2 { point(2) } else { point(0) };
    document
        .selection()
        .set_base_and_extent(anchor, from, focus, to)
        .unwrap();
}

fn press(document: &Document, key: char) {
    let mut text = [0; 4];
    document
        .dispatch_key_event(
            KeyEventType::Down,
            i32::from(key.to_ascii_uppercase() as u8),
            Some(key.encode_utf8(&mut text)),
            Modifiers::CTRL,
        )
        .unwrap();
}

fn inner_html(element: &Element) -> String {
    fn read(node: &Node) -> HtmlNode {
        let Some(element) = node.as_element() else {
            return HtmlNode::Text(node.as_text().unwrap().data().unwrap());
        };
        let attributes = element.attributes().unwrap();
        HtmlNode::Element {
            name: element.local_name().unwrap().unwrap(),
            attributes,
            children: node.child_nodes().unwrap().iter().map(read).collect(),
        }
    }
    let children = Node::from(element.clone()).child_nodes().unwrap();
    html_of(&children.iter().map(read).collect::<Vec<_>>())
}

type Declarations = BTreeMap<String, String>;

fn declarations(style: &str) -> Declarations {
    let hex = |value: &str| {
        let digits = value.strip_prefix('#').filter(|digits| digits.len() == 6)?;
        let number = u32::from_str_radix(digits, 16).ok()?;
        let [_, r, g, b] = number.to_be_bytes();
        Some(format!("rgb({r}, {g}, {b})"))
    };
    style
        .split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, value)| {
            let value = value.trim();
            let name = match name.trim() {
                "text-decoration-line" => "text-decoration",
                name => name,
            };
            (
                name.to_owned(),
                hex(value).unwrap_or_else(|| value.to_owned()),
            )
        })
        .collect()
}

fn write_declarations(declarations: &Declarations) -> String {
    declarations
        .iter()
        .map(|(name, value)| format!("{name}: {value}; "))
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Sort the attributes and the declarations, and leave comments out.
fn canonical(html: &str) -> String {
    fn sort(node: HtmlNode) -> HtmlNode {
        let HtmlNode::Element {
            name,
            attributes,
            children,
        } = node
        else {
            return node;
        };
        // The recording's trees don't keep the order of attributes.
        let attributes: BTreeMap<String, String> = attributes.into_iter().collect();
        HtmlNode::Element {
            name,
            attributes: attributes
                .into_iter()
                .map(|(name, value)| {
                    let value = if name == "style" {
                        write_declarations(&declarations(&value))
                    } else {
                        value
                    };
                    (name, value)
                })
                .collect(),
            children: children.into_iter().map(sort).collect(),
        }
    }
    html_of(&parse_html(html).into_iter().map(sort).collect::<Vec<_>>())
}

/// Each text with all that `span` and `b` elements around it say, without
/// what the block they are in says too.
fn styled(html: &str) -> String {
    fn walk(
        nodes: Vec<HtmlNode>,
        block: &Declarations,
        around: &Declarations,
        out: &mut Vec<HtmlNode>,
    ) {
        for node in nodes {
            let HtmlNode::Element {
                name,
                mut attributes,
                children,
            } = node
            else {
                let text = node.text_content();
                let mut style = around.clone();
                style.retain(|name, value| block.get(name) != Some(value));
                let style = write_declarations(&style);
                if let Some(HtmlNode::Element {
                    name,
                    attributes,
                    children,
                }) = out.last_mut()
                {
                    let same = name == "span" && attributes[0].1 == style;
                    if let (true, Some(HtmlNode::Text(last))) = (same, children.last_mut()) {
                        last.push_str(&text);
                        continue;
                    }
                }
                out.push(HtmlNode::Element {
                    name: "span".into(),
                    attributes: vec![("style".into(), style)],
                    children: vec![HtmlNode::Text(text)],
                });
                continue;
            };
            if name == "span" || name == "b" {
                let mut inner = around.clone();
                if name == "b" {
                    inner.insert("font-weight".into(), "bold".into());
                }
                if let Some((_, style)) = attributes.iter().find(|(name, _)| name == "style") {
                    inner.extend(declarations(style));
                }
                walk(children, block, &inner, out);
                continue;
            }
            for (name, value) in &mut attributes {
                if name == "style" {
                    *value = write_declarations(&declarations(value));
                }
            }
            let mut inside = Vec::new();
            let mut inner = block.clone();
            if let Some((_, style)) = attributes.iter().find(|(name, _)| name == "style") {
                inner.extend(declarations(style));
            }
            walk(children, &inner, &Declarations::new(), &mut inside);
            out.push(HtmlNode::Element {
                name,
                attributes,
                children: inside,
            });
        }
    }
    let mut out = Vec::new();
    let nothing = Declarations::new();
    walk(parse_html(html), &nothing, &nothing, &mut out);
    html_of(&out)
}

/// The cases that differ in how the markup is written, not in what it shows.
const STYLED: [&str; 18] = [
    // Chromium puts one `span` around a coloured line with its `br`, and
    // merges the styles of nested ones.
    "bare-end/editor-lines",
    "bare-end/inner-break",
    "bare/editor-lines",
    "bare/inner-break",
    "bare/styled-paragraph",
    "bare/wrapped",
    "editor-lines",
    "empty/inner-break",
    "item-end/inner-break",
    "item/inner-break",
    "paragraph-empty/inner-break",
    "paragraph-end/editor-lines",
    "paragraph-start/inner-break",
    "paragraph/editor-lines",
    "empty/editor-lines",
    "paragraph-empty/editor-lines",
    "paragraph-start/editor-lines",
    // The bold is a `b` in each paragraph and not a `span`.
    "bold-around-blocks",
];

/// What Div gives instead, by case.
const OTHER: [(&str, &str); 32] = [
    // Chromium leaves the new item without anything in it; Div's caret needs the
    // line that a `br` makes.
    (
        "bare-end/copied-item",
        "abcd<ul><li>x</li><li><br></li></ul>",
    ),
    ("empty/copied-item", "<ul><li>x</li><li><br></li></ul>"),
    (
        "item-end/copied-heading",
        "<ul><li>abcd<h2>x</h2></li><li><br></li><li>e</li></ul>",
    ),
    (
        "item-end/copied-item",
        "<ul><li>abcd</li><li>x</li><li><br></li><li>e</li></ul>",
    ),
    (
        "item-end/copied-paragraph",
        "<ul><li>abcdx</li><li><br></li><li>e</li></ul>",
    ),
    (
        "paragraph-empty/copied-item",
        "<p>ab</p><ul><li>x</li><li><br></li></ul><p>cd</p>",
    ),
    (
        "paragraph-end/copied-item",
        "<p>abcd</p><ul><li>x</li><li><br></li></ul>",
    ),
    // Chromium leaves a `br` at the end of the line, and a no-break space at the
    // end of a `pre`; neither shows.
    ("bare/one-div", "abxcd"),
    ("bare/one-paragraph", "abxcd"),
    ("item/one-div", "<ul><li>abxcd</li><li>e</li></ul>"),
    ("item/one-paragraph", "<ul><li>abxcd</li><li>e</li></ul>"),
    ("bare-start/preformatted", "<pre>x</pre>&nbsp; yabcd"),
    (
        "paragraph-start/preformatted",
        "<pre>x</pre><p>&nbsp; yabcd</p>",
    ),
    // Chromium loses the colour of a line that goes into a list item, and the
    // spaces around a word that goes into bold text.
    (
        "item-end/styled-paragraph",
        r#"<ul><li>abcd<span style="color: rgb(255, 0, 0);">x</span><p>y</p></li><li>e</li></ul>"#,
    ),
    (
        "item-end/wrapped",
        r#"<ul><li>abcd<span style="color: rgb(255, 0, 0);">x</span><div style="border: 1px solid; color: rgb(255, 0, 0);"><p>y</p></div></li><li>e</li></ul>"#,
    ),
    (
        "item/styled-paragraph",
        r#"<ul><li>ab<span style="color: rgb(255, 0, 0);">x</span><br>ycd</li><li>e</li></ul>"#,
    ),
    (
        "item/wrapped",
        r#"<ul><li>ab<span style="color: rgb(255, 0, 0);">x</span><br><span style="color: rgb(255, 0, 0);">y</span>cd</li><li>e</li></ul>"#,
    ),
    (
        "item-end/editor-lines",
        r#"<ul><li>abcd<span style="background-color: rgb(30, 30, 30); color: rgb(212, 212, 212); font-family: Consolas, monospace; white-space: pre;"><span style="color: rgb(86, 156, 214);">let</span><span style="color: rgb(212, 212, 212);"> x</span></span><div style="background-color: rgb(30, 30, 30); color: rgb(212, 212, 212); font-family: Consolas, monospace; white-space: pre;"><div>&nbsp;&nbsp;y</div></div></li><li>e</li></ul>"#,
    ),
    (
        "item/editor-lines",
        r#"<ul><li>ab<span style="background-color: rgb(30, 30, 30); color: rgb(212, 212, 212); font-family: Consolas, monospace; white-space: pre;"><span style="color: rgb(86, 156, 214);">let</span><span style="color: rgb(212, 212, 212);"> x</span></span><br><span style="background-color: rgb(30, 30, 30); color: rgb(212, 212, 212); font-family: Consolas, monospace; white-space: pre;">&nbsp;&nbsp;y</span>cd</li><li>e</li></ul>"#,
    ),
    ("bold/spaces", "<p>a<b>b</b> x <b>cd</b>e</p>"),
    // The size of the copied text is that of the paragraph, so it is left out.
    (
        "copied-words",
        r#"<p>ab<span style="font-family: serif;">x</span>cd</p>"#,
    ),
    // The two marks of a fragment inside the HTML count on every system;
    // Chromium on Linux takes them for comments.
    ("fragment", "<p>ab<b>x</b>cd</p>"),
    ("fragment-in-bold", "<p>ab<b>x</b>cd</p>"),
    ("fragment-paragraphs", "<p>abx</p><p>ycd</p>"),
    // White space that only lays out the source is left out.
    (
        "layout-space",
        "<p>ab</p><ul><li>x z</li><li>y</li></ul><p>cd</p>",
    ),
    // Nothing loads: no frames, and no pictures from the network.
    ("embedded", "<p>abxoycd</p>"),
    ("event-attribute", "<p>ab<b>x</b>cd</p>"),
    ("remote-picture", r#"<p>ab<img alt="p">cd</p>"#),
    // A style sheet in the HTML is not applied.
    ("style-element", "<p>abxcd</p>"),
    // A list inside an item stays inside it.
    (
        "list-and-paragraph-in-item",
        "<ul><li>ab<ul><li>x</li></ul>ycd</li></ul>",
    ),
    // What word processors add: Div drops their own elements and splits a
    // wrapper around paragraphs.
    (
        "docs",
        r#"<p>ab<span style="line-height: 1.38;"><span id="docs-internal-guid-1"><span style="font-family: Arial,sans-serif; font-size: 11pt; font-weight: 700;">x</span></span></span></p><p dir="ltr"><span id="docs-internal-guid-1">y</span></p><p>cd</p>"#,
    ),
    (
        "office",
        r#"<p>ab<span lang="EN-US" style="font-family: &quot;Aptos&quot;,sans-serif;">x</span></p><p><b>y</b>&nbsp;cd</p>"#,
    ),
];

/// Chromium sends `beforeinput` and `input` without data here and changes
/// nothing; Div sends neither.
const NO_INPUT_EVENTS: &str = "plaintext-only-html-alone";

/// Collects what is wrong, so that one run shows all of it.
#[derive(Default)]
struct Report(Vec<String>);

impl Report {
    fn same(&mut self, case: &str, what: &str, got: &Value, expected: &Value) {
        if got != expected {
            self.0
                .push(format!("{case}: {what}\n  gives {got}\n  not   {expected}"));
        }
    }

    fn finish(self) {
        assert!(
            self.0.is_empty(),
            "{} wrong\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

const STYLE: &str = "body{margin:0;font:16px/20px sans-serif}#side{color:rgb(200,0,0);\
    background:rgb(240,240,0);text-transform:uppercase;letter-spacing:1px}\
    .big{font-size:24px;font-weight:700}";

/// Copies that differ: Chromium's markup, and Div's in its place.
const COPIED: [(&str, &str, &str); 1] = [
    // `center` also centres blocks in Chromium, with a value of its own.
    (
        "in-center",
        "text-align: -webkit-center",
        "text-align: center",
    ),
];

#[test]
fn a_copy_holds_the_formatting() {
    let mut report = Report::default();
    for (name, case) in cases(COPY) {
        let document = document(STYLE);
        append(&document, &document.body(), &case["tree"]);
        select(&document, &document.body(), &case["selection"]);
        press(&document, 'c');
        let content = document.clipboard_content().unwrap();
        report.same(&name, "text", &json!(content.text), &case["text"]);
        // Chromium writes a space at the edge of a text as a no-break one.
        let expected = case["html"].as_str().unwrap();
        let mut expected = canonical(&expected.replace("<span>\u{a0}</span>", " "));
        if let Some((_, theirs, ours)) = COPIED.iter().find(|(case, ..)| *case == name) {
            assert!(expected.contains(theirs), "{name}: {expected}");
            expected = expected.replace(theirs, ours);
        }
        let html = canonical(&content.html.unwrap_or_default());
        report.same(&name, "html", &json!(html), &json!(expected));
    }
    report.finish();
}

/// The page of the recorded events.
const FIELDS: &str = "<p id=\"p\">some text</p><input id=\"field\" value=\"abcdef\">\
    <input id=\"fixed\" readonly value=\"abcdef\">\
    <input id=\"secret\" type=\"password\" value=\"abcdef\"><textarea id=\"area\">abc\ndef</textarea>\
    <button id=\"button\">b</button><input id=\"check\" type=\"checkbox\">\
    <div id=\"host\" contenteditable=\"true\">a <b>bcd</b> e</div>\
    <div id=\"plain\" contenteditable=\"plaintext-only\">abc</div>";

/// The markup without the styles a copy carries, which `COPY` compares.
fn unstyled(html: &str) -> String {
    fn strip(node: HtmlNode) -> HtmlNode {
        match node {
            HtmlNode::Element { name, children, .. } => HtmlNode::Element {
                name,
                attributes: Vec::new(),
                children: children.into_iter().map(strip).collect(),
            },
            text => text,
        }
    }
    let html = html.replace("<span>\u{a0}</span>", " ");
    html_of(&parse_html(&html).into_iter().map(strip).collect::<Vec<_>>())
}

#[test]
fn the_keys_send_the_events_and_fill_the_clipboard() {
    let mut report = Report::default();
    for (name, case) in cases(EVENTS) {
        let document = document("");
        append_html(&document, &document.body(), &parse_html(FIELDS));
        let get = |id: &str| document.element_by_id(id).unwrap().unwrap();
        document
            .set_clipboard_content(ClipboardContent {
                text: Some("seeded".into()),
                html: Some("<b>seeded</b>".into()),
                ..ClipboardContent::default()
            })
            .unwrap();
        let (spot, action) = name.split_once(['-']).unwrap();
        let place = action.split('-').next().unwrap();
        match (spot, place) {
            ("nothing", _) => {}
            ("page", _) => document.selection().select_all_children(&get("p")).unwrap(),
            ("button" | "check", _) => get(spot).focus().unwrap(),
            ("host" | "plain", _) => {
                let host = get(spot);
                host.focus().unwrap();
                if place == "caret" {
                    select(&document, &host, &json!([[0], 1]));
                } else {
                    document.selection().select_all_children(&host).unwrap();
                }
            }
            (field, _) => {
                let (start, end) = match (field, place) {
                    (_, "caret") => (2, 2),
                    ("area", _) => (1, 5),
                    _ => (1, 3),
                };
                get(field).focus().unwrap();
                get(field).set_selection(start, end).unwrap();
            }
        }
        let own = name.ends_with("-own");
        let fills = own || name.ends_with("-data");
        let prevents = own || name.ends_with("-prevent");
        let log = Rc::new(RefCell::new(Vec::new()));
        for kind in ["copy", "cut", "paste", "beforeinput", "input"] {
            let log = log.clone();
            document
                .on(kind, move |event| {
                    let target = event.target().unwrap();
                    let id = target.get_attribute("id").unwrap();
                    let data = event.data_transfer();
                    let get = |format| data.map(|data| data.get_data(format));
                    log.borrow_mut().push(json!({
                        "type": kind,
                        "target": id.or(target.local_name().unwrap()),
                        "inputType": event.input_info().map(|info| info.input_type().as_str()),
                        "data": event.input_info().and_then(|info| info.data()),
                        "types": data.map(|data| data.types()),
                        "html": get("text/html"),
                        "text": get("text/plain"),
                        "cancelable": event.cancelable(),
                        "bubbles": event.bubbles(),
                    }));
                    let Some(data) = event.clipboard_data() else {
                        return;
                    };
                    if fills {
                        data.set_data("text/html", "<u>own</u>");
                        data.set_data("Text", "own");
                        data.set_data("app/x", "own x");
                    }
                    if prevents {
                        event.prevent_default();
                    }
                })
                .unwrap();
        }
        let key = case["key"].as_str().unwrap();
        press(&document, key.chars().next().unwrap());
        let seen = Value::Array(std::mem::take(&mut *log.borrow_mut()));
        report.same(&name, "events", &seen, &case["events"]);

        let value = |id: &str| json!(get(id).control_value().unwrap().unwrap());
        let html = |id: &str| json!(inner_html(&get(id)));
        let state = json!([
            value("field"),
            value("fixed"),
            value("secret"),
            value("area"),
            html("host"),
            html("plain")
        ]);
        report.same(&name, "state", &state, &case["state"]);

        let content = document.clipboard_content().unwrap();
        let x = content.custom.iter().find(|(name, _)| name == "app/x");
        let held = json!({
            "html": unstyled(&content.html.unwrap_or_default()),
            "text": content.text.unwrap_or_default(),
            "x": x.map_or("", |(_, value)| value),
        });
        let expected = &case["held"];
        let expected = json!({
            "html": unstyled(expected["html"].as_str().unwrap()),
            "text": expected["text"],
            "x": expected["x"],
        });
        report.same(&name, "clipboard", &held, &expected);
    }
    report.finish();
}

/// An editing host with nodes, and what it hears.
fn host(document: &Document, mode: &str, nodes: &Value) -> (Element, Rc<RefCell<Vec<Value>>>) {
    let host = Element::create(document, "div").unwrap();
    host.set_attribute("contenteditable", mode).unwrap();
    document.body().append_child(&host).unwrap();
    append(document, &host, nodes);
    let log = Rc::new(RefCell::new(Vec::new()));
    for kind in ["beforeinput", "input", "paste", "drop"] {
        let log = log.clone();
        host.on(kind, move |event| {
            let data = event.data_transfer();
            let get = |format| data.map(|data| data.get_data(format));
            log.borrow_mut().push(json!({
                "type": kind,
                "inputType": event.input_info().map(|info| info.input_type().as_str()),
                "data": event.input_info().and_then(|info| info.data()),
                "types": data.map(|data| data.types()),
                "html": get("text/html"),
                "text": get("text/plain"),
                "cancelable": event.cancelable(),
            }));
        })
        .unwrap();
    }
    host.focus().unwrap();
    (host, log)
}

#[test]
fn a_paste_puts_the_formatted_text_in() {
    let mut report = Report::default();
    for (name, case) in cases(PASTE) {
        let document = document("");
        let (host, log) = host(&document, case["mode"].as_str().unwrap(), &case["tree"]);
        let before = inner_html(&host);
        select(&document, &host, &case["selection"]);
        document
            .set_clipboard_content(ClipboardContent {
                text: case["text"].as_str().map(str::to_owned),
                html: case["html"].as_str().map(str::to_owned),
                ..ClipboardContent::default()
            })
            .unwrap();
        press(&document, 'v');
        let after = inner_html(&host);
        let theirs = case["after"].as_str().unwrap();
        let other = OTHER.iter().find(|(case, _)| *case == name);
        if let Some((_, ours)) = other {
            let after = canonical(&after);
            assert_ne!(after, canonical(theirs), "{name} is as in Chromium now");
            report.same(&name, "markup", &json!(after), &json!(ours));
        } else if STYLED.contains(&name.as_str()) {
            let (after, theirs) = (styled(&after), styled(theirs));
            report.same(&name, "text styles", &json!(after), &json!(theirs));
        } else {
            let (after, theirs) = (canonical(&after), canonical(theirs));
            report.same(&name, "markup", &json!(after), &json!(theirs));
        }
        let seen = Value::Array(std::mem::take(&mut *log.borrow_mut()));
        let mut events = case["events"].clone();
        if name == NO_INPUT_EVENTS {
            events.as_array_mut().unwrap().truncate(1);
        }
        report.same(&name, "events", &seen, &events);
        press(&document, 'z');
        report.same(&name, "undone", &json!(inner_html(&host)), &json!(before));
        press(&document, 'y');
        report.same(&name, "redone", &json!(inner_html(&host)), &json!(after));
    }
    report.finish();
}

/// Another program can put anything on the clipboard: a paste keeps the text of
/// elements nested without end, and layout has the stack it needs for them.
#[test]
fn a_paste_nested_without_end_goes_in() {
    for tag in ["ul", "div", "table", "b", "<td><table>"] {
        let html = match tag {
            "<td><table>" => "<table><td>".repeat(5000),
            tag => format!("<{tag}><li>").repeat(5000),
        };
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                let document = document("");
                let (host, _) = host(&document, "true", &json!([["p", {}, ["ab"]]]));
                select(&document, &host, &json!([[0, 0], 1]));
                document
                    .set_clipboard_content(ClipboardContent {
                        html: Some(html + "x"),
                        ..ClipboardContent::default()
                    })
                    .unwrap();
                press(&document, 'v');
                assert_eq!(host.text_content().unwrap(), "axb");
                assert!(host.bounding_rect().unwrap().is_some());
                press(&document, 'z');
                assert_eq!(inner_html(&host), "<p>ab</p>");
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

/// Drag what `items` says from another element to the middle of the host's
/// first text. The data goes in as Chromium puts it, with one difference:
/// Chromium adds a space on a side where two words would touch.
#[cfg(feature = "testing")]
#[test]
fn a_drop_puts_the_formatted_text_in() {
    use div::testing::TestApp;
    use div::{LogicalSize, MouseButton, Point};

    let mut report = Report::default();
    for (name, case) in cases(DROP) {
        let mut app =
            TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
        let document = app.document().clone();
        let source = Element::create(&document, "div").unwrap();
        source.set_attribute("draggable", "true").unwrap();
        source.set_text("source").unwrap();
        document.body().append_child(&source).unwrap();
        let items = case["items"].clone();
        source
            .on("dragstart", move |event| {
                for item in items.as_array().unwrap() {
                    let data = event.data_transfer().unwrap();
                    data.set_data(item[0].as_str().unwrap(), item[1].as_str().unwrap());
                }
            })
            .unwrap();
        let (host, log) = host(&document, "true", &json!([["p", {}, ["abcd"]]]));
        app.advance_frame(16.0);
        let text = node_at(&host, &json!([0, 0]));
        let caret = text.as_text().unwrap().range_client_rects(0..2).unwrap()[0];
        let from = source.bounding_rect().unwrap().unwrap();
        let (x, y) = (f64::from(from.x) + 5.0, f64::from(from.y) + 5.0);
        app.pointer_down(Point::new(x, y), MouseButton::Main, Modifiers::NONE);
        app.pointer_move(Point::new(x + 10.0, y), Modifiers::NONE);
        let to = Point::new(
            f64::from(caret.x + caret.width),
            f64::from(caret.y + caret.height / 2.0),
        );
        app.pointer_move(to, Modifiers::NONE);
        app.pointer_move(to, Modifiers::NONE);
        app.pointer_up(to, MouseButton::Main, Modifiers::NONE);

        let theirs = case["after"].as_str().unwrap();
        let theirs = theirs.replace("&nbsp;", "").replace(' ', "");
        report.same(&name, "markup", &json!(inner_html(&host)), &json!(theirs));
        let mut seen = std::mem::take(&mut *log.borrow_mut());
        let mut events = case["events"].as_array().unwrap().clone();
        // The formats of a drop come in the order the system gives them.
        for event in seen.iter_mut().chain(&mut events) {
            if let Some(types) = event["types"].as_array_mut() {
                types.sort_by_key(|format| format.to_string());
            }
        }
        report.same(&name, "events", &json!(seen), &json!(events));
        // Formatted text stays selected, and text leaves the caret behind it.
        let chosen = document.selection().text().unwrap();
        let expected = match name.as_str() {
            "text" => "",
            "html" => "x",
            _ => "x\n\ny",
        };
        report.same(&name, "selection", &json!(chosen), &json!(expected));
    }
    report.finish();
}

//! List markers, the counter `list-item`, `@counter-style`, pictures in
//! `content` and `text-wrap: balance` with forced breaks, against pinned
//! Chromium 147 (`tools/qualification/capture_generated_lists_oracle.py`).
//!
//! What still differs is listed by name, and a listed difference that goes
//! away fails too.

#[path = "support/accessibility_tree.rs"]
#[allow(dead_code)]
mod accessibility_tree;

use accessibility_tree::Tree;
use div::prelude::*;
use div::typed_style::counter_styles::CounterStyles;
use div::typed_style::stylesheet::StyleSheet;
use div::{Document, Element};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/generated-lists-v1/chromium-linux.json");
const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");
const RED: [u8; 3] = [255, 0, 0];

fn oracle() -> Value {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

/// An empty page of the recording's size with the sheet `css`, which Div reads
/// whole.
fn page(css: &str) -> Document {
    let (document, report) = page_and_report(css, 1.0);
    assert_eq!(report, "");
    document
}

/// The page on a display with `scale` device pixels to a CSS pixel,
/// and what of `css` Div does not know.
fn page_and_report(css: &str, scale: f64) -> (Document, String) {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap(),
    )
    .unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(AHEM),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let sheet = format!(
        "body {{ margin: 8px; font: 10px/10px Ahem; background: #fff }}
         ol {{ list-style-type: decimal }}
         {css}"
    );
    let (sheet, report) = StyleSheet::from_css(&sheet);
    document.adopt_stylesheet(&sheet).unwrap();
    let problems = report.is_empty().then(String::new);
    (document, problems.unwrap_or_else(|| format!("{report:?}")))
}

/// An element of a page, and the index of its parent among them.
struct Node {
    tag: String,
    class: String,
    element: Element,
    parent: Option<usize>,
}

/// Append the elements of `markup`, in which `li` ends where the next one or
/// the list does. Text goes into a `span`, whose box is the text's.
fn fill(document: &Document, markup: &str) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let append = |nodes: &mut Vec<Node>, open: &[usize], tag: &str| {
        let element = Element::create(document, tag).unwrap();
        let parent = open.last().copied();
        match parent {
            Some(parent) => nodes[parent].element.append_child(&element).unwrap(),
            None => document.body().append_child(&element).unwrap(),
        };
        nodes.push(Node {
            tag: tag.to_owned(),
            class: String::new(),
            element: element.clone(),
            parent,
        });
        element
    };
    let mut rest = markup;
    while !rest.is_empty() {
        let Some(tag) = rest.strip_prefix('<') else {
            let end = rest.find('<').unwrap_or(rest.len());
            let span = append(&mut nodes, &open, "span");
            span.set_text(&rest[..end]).unwrap();
            rest = &rest[end..];
            continue;
        };
        let end = tag.find('>').unwrap();
        let (tag, after) = (&tag[..end], &tag[end + 1..]);
        rest = after;
        let name = tag.split(' ').next().unwrap();
        if let Some(name) = name.strip_prefix('/') {
            while nodes[open.pop().unwrap()].tag != name {}
            continue;
        }
        if name == "li" && open.last().is_some_and(|last| nodes[*last].tag == "li") {
            open.pop();
        }
        let element = append(&mut nodes, &open, name);
        for attribute in tag[name.len()..].split_terminator(' ').skip(1) {
            let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            let value = value.trim_matches('\'');
            element.set_attribute(name, value).unwrap();
            if name == "class" {
                nodes.last_mut().unwrap().class = value.to_owned();
            }
        }
        open.push(nodes.len() - 1);
    }
    nodes
}

/// The places of the elements that are `li`, by tag or by class.
fn items(nodes: &[Node]) -> Vec<usize> {
    let is_item = |node: &Node| node.tag == "li" || node.class == "li";
    (0..nodes.len()).filter(|at| is_item(&nodes[*at])).collect()
}

fn first_child(nodes: &[Node], parent: usize) -> Option<&Node> {
    nodes.iter().find(|node| node.parent == Some(parent))
}

/// Compare with `gaps`, which names the cases that differ and why.
fn finish(wrong: Vec<(String, String)>, gaps: &[(&str, &str)]) {
    let gap = |name: &str| gaps.iter().position(|(gap, _)| name.starts_with(gap));
    let found: Vec<String> = wrong
        .iter()
        .filter(|(name, _)| gap(name).is_none())
        .map(|(name, text)| format!("{name}: {text}"))
        .collect();
    let gone: Vec<&str> = (gaps.iter().enumerate())
        .filter(|(index, _)| !wrong.iter().any(|(name, _)| gap(name) == Some(*index)))
        .map(|(_, (gap, _))| *gap)
        .collect();
    assert!(
        found.is_empty() && gone.is_empty(),
        "{} differ: {found:#?}\nno longer different: {gone:?}",
        found.len()
    );
}

#[test]
fn counter_styles_write_chromiums_markers() {
    let oracle = oracle();
    let rules: String = (oracle["rules"].as_object().unwrap().iter())
        .map(|(name, body)| format!("@counter-style {name} {{ {} }}\n", body.as_str().unwrap()))
        .collect();
    let (sheet, report) = StyleSheet::from_css(&rules);
    assert!(report.is_empty(), "{report:?}");
    let styles = CounterStyles::new(sheet.counter_styles().iter().map(|style| &style.rule));
    let values = oracle["values"].as_array().unwrap();
    let mut wrong = Vec::new();
    for (name, texts) in oracle["styles"].as_object().unwrap() {
        for (value, chromium) in values.iter().zip(texts.as_array().unwrap()) {
            let text = styles.marker(name, value.as_i64().unwrap() as i32);
            if text != chromium.as_str().unwrap() {
                wrong.push((
                    format!("{name} {value}"),
                    format!("Chromium {chromium}, Div {text:?}"),
                ));
            }
        }
    }
    finish(wrong, &[]);
}

#[test]
fn list_items_have_chromiums_numbers() {
    let oracle = oracle();
    // From -9 on, every number has one more letter.
    let symbols: Vec<String> = (1..50).map(|letters| "x".repeat(letters)).collect();
    let bars = format!(
        "@counter-style bars {{ system: fixed -9; suffix: ''; symbols: {} }}
         body, ol, ul {{ margin: 0; padding: 0 }}",
        symbols.join(" ")
    );
    let mut wrong = Vec::new();
    for (name, case) in oracle["number_cases"].as_object().unwrap() {
        let [style, markup] = [0, 1].map(|index| case[index].as_str().unwrap());
        let item = if name == "no-list" { ".li" } else { "li" };
        for (how, shown) in [
            ("plain", "ITEM { list-style: bars inside }"),
            (
                "marker",
                "ITEM { list-style: bars inside }
                 ITEM::marker { content: counter(list-item, bars) }",
            ),
            (
                "before",
                "ITEM { list-style: none } ITEM::before { content: counter(list-item, bars) }",
            ),
        ] {
            let shown = shown.replace("ITEM", item);
            let document = page(&format!("{bars} {shown} {style}"));
            let nodes = fill(&document, markup);
            document.update_all().unwrap();
            let numbers: Vec<Option<i64>> = items(&nodes)
                .into_iter()
                .map(|item| {
                    let left = nodes[item].element.bounding_rect().unwrap()?.x;
                    let text = &first_child(&nodes, item)?.element;
                    let text = text.bounding_rect().unwrap()?;
                    (text.width > 0.0).then(|| ((text.x - left) / 10.0).round() as i64 - 10)
                })
                .collect();
            if json!(numbers) != oracle["numbers"][name][how] {
                let chromium = &oracle["numbers"][name][how];
                wrong.push((
                    format!("{name} {how}"),
                    format!("Chromium {chromium}, Div {numbers:?}"),
                ));
            }
        }
    }
    let nested = "by CSS Lists 3, section 4.4.1, the counter that an item resets is also its next \
                  siblings'; Chromium goes on with the list's";
    finish(
        wrong,
        &[("reset-item marker", nested), ("reset-item before", nested)],
    );
}

#[test]
fn balance_ends_at_the_first_forced_break() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    for (name, lines) in oracle["wraps"].as_object().unwrap() {
        let (case, width) = name.split_once('@').unwrap();
        let document = page("p { margin: 0; text-wrap: balance } span { font-weight: 400 }");
        // Each word has a box of its own, for its line.
        let text = oracle["wrap_cases"][case].as_str().unwrap();
        let paragraph = Element::create(&document, "p").unwrap();
        paragraph
            .set_attribute("style", &format!("width: {width}px"))
            .unwrap();
        document.body().append_child(&paragraph).unwrap();
        let mut words = Vec::new();
        for (index, part) in text.split("<br>").enumerate() {
            if index > 0 {
                let line_break = Element::create(&document, "br").unwrap();
                paragraph.append_child(&line_break).unwrap();
            }
            for (index, word) in part.split(' ').enumerate() {
                if index > 0 {
                    paragraph.create_text_child(" ").unwrap();
                }
                let span = Element::create(&document, "span").unwrap();
                span.set_text(word).unwrap();
                paragraph.append_child(&span).unwrap();
                words.push((span, word));
            }
        }
        document.update_all().unwrap();
        let mut found: Vec<(f32, String)> = Vec::new();
        for (span, word) in words {
            let top = span.bounding_rect().unwrap().unwrap().y;
            match found.last_mut().filter(|(line, _)| *line == top) {
                Some((_, line)) => *line += &format!(" {word}"),
                None => found.push((top, word.to_owned())),
            }
        }
        let found: Vec<String> = found.into_iter().map(|(_, line)| line).collect();
        if json!(found) != *lines {
            wrong.push((name.clone(), format!("Chromium {lines}, Div {found:?}")));
        }
    }
    finish(wrong, &[]);
}

#[test]
fn pictures_in_content_have_their_natural_size() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    for (name, size) in oracle["pictures"].as_object().unwrap() {
        let content = oracle["picture_cases"][name].as_str().unwrap();
        let document = page(&format!(
            "b {{ display: inline-block; font-weight: 400 }} b::before {{ {content} }}"
        ));
        let nodes = fill(&document, "<b></b>");
        document.update_all().unwrap();
        let rect = nodes[0].element.bounding_rect().unwrap().unwrap();
        if json!([rect.width as i64, rect.height as i64]) != *size {
            wrong.push((name.clone(), format!("Chromium {size}, Div {rect:?}")));
        }
    }
    finish(wrong, &[]);
}

const MARKER_GAPS: [(&str, &str); 5] = [
    (
        "gradient-content",
        "Chromium's picture fills the line; gradients are no `content` in Div",
    ),
    (
        "unsized-content-inside",
        "a vector picture without a size fills the line",
    ),
    ("text-24-inside", WIDE_MARKER),
    ("text-40-inside", WIDE_MARKER),
    (
        "unsized-image",
        "the soft edge of a vector picture that is not on whole pixels",
    ),
];
const WIDE_MARKER: &str = "text that does not fit beside an inside marker starts the next line";

/// The bounds of what is red in the page's top left corner.
fn red_bounds(document: &Document, scale: usize) -> Option<[usize; 4]> {
    let bitmap = document.render_to_bitmap().unwrap();
    let mut bounds: Option<[usize; 4]> = None;
    for y in 0..160 * scale {
        for x in 0..300 * scale {
            let at = y * bitmap.stride() + x * 4;
            if bitmap.pixels()[at..at + 3] == RED {
                let [left, top, right, bottom] = bounds.unwrap_or([x, y, x + 1, y + 1]);
                bounds = Some([left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]);
            }
        }
    }
    bounds
}

/// Compare the cases of `group`, drawn with `scale` device pixels to a CSS
/// pixel.
fn compare_markers(group: &str, scale: f64, gaps: &[(&str, &str)]) {
    let oracle = oracle();
    let base = oracle["marker_base"].as_str().unwrap();
    let mut wrong = Vec::new();
    for (name, chromium) in oracle[group].as_object().unwrap() {
        let case = &oracle["marker_cases"][name];
        let [style, item_markup] = [0, 1].map(|index| case[index].as_str().unwrap());
        let (document, report) = page_and_report(&format!("{base} {style}"), scale);
        assert!(
            report.is_empty() || name.starts_with("gradient-content"),
            "{name}: {report}"
        );
        let nodes = fill(&document, &format!("<ol>{item_markup}</ol>"));
        document.update_all().unwrap();
        let rect = |element: &Element| {
            let rect = element.bounding_rect().unwrap().unwrap();
            [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height].map(f64::from)
        };
        let item = items(&nodes)[0];
        let has_text = item_markup
            .split('<')
            .skip(1)
            .any(|part| !part.ends_with('>'));
        let text = first_child(&nodes, item).filter(|_| has_text);
        // The first line of the text, whose box can hold several.
        let text = text.map(|text| match text.element.client_rects().unwrap().first() {
            Some(first) if text.tag == "span" => [
                first.x,
                first.y,
                first.x + first.width,
                first.y + first.height,
            ]
            .map(f64::from),
            _ => rect(&text.element),
        });
        let found = json!({
            "picture": red_bounds(&document, scale as usize),
            "item": rect(&nodes[item].element),
            "text": text,
        });
        // In sixty-fourths of a pixel, without what depends on how letters are
        // drawn: the outermost columns of red ones are not pure red in the
        // recording, and Windows has other heights, and 32px and not 32.015625px
        // for the width of two letters at 16px.
        let linux = cfg!(target_os = "linux");
        let units = |value: &Value| -> Vec<Vec<i64>> {
            let part = |part: &str| {
                let numbers = value[part].as_array().into_iter().flatten().enumerate();
                let is_compared = |index: usize| match part {
                    "text" => linux || index % 2 == 1,
                    "picture" if name.starts_with("text-") => linux && index % 2 == 1,
                    _ => true,
                };
                numbers
                    .filter(|(index, _)| is_compared(*index))
                    .map(|(_, number)| (number.as_f64().unwrap() * 64.0).round() as i64)
                    .collect()
            };
            ["picture", "item", "text"].map(part).into()
        };
        if units(&found) != units(chromium) {
            wrong.push((
                name.clone(),
                format!("\n  Chromium {chromium}\n  Div      {found}"),
            ));
        }
    }
    finish(wrong, gaps);
}

#[test]
fn markers_stand_where_chromium_puts_them() {
    let mut gaps = MARKER_GAPS.to_vec();
    // A text's sides are compared on Linux only.
    if cfg!(target_os = "linux") {
        let halves = "Chromium rounds the number and its full stop up to sixty-fourths apart, \
                      where they run in two directions";
        gaps.push(("missing-image-inside-rtl-16px", halves));
    }
    compare_markers("markers", 1.0, &gaps);
}

#[test]
fn markers_stand_where_chromium_puts_them_at_two_pixels_to_one() {
    compare_markers("scaled", 2.0, &[]);
}

#[test]
fn a_screen_reader_hears_chromiums_texts() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    for (name, case) in oracle["content_cases"].as_object().unwrap() {
        let [style, markup] = [0, 1].map(|index| case[index].as_str().unwrap());
        let document = page(style);
        fill(&document, markup);
        document.update_all().unwrap();
        // The recording lists the tree level by level.
        let mut found = Vec::new();
        let mut level = Tree::read(&document).seen();
        while !level.is_empty() {
            for node in &level {
                if ["ListMarker", "StaticText"].contains(&node.role.as_str()) {
                    found.push(node.fields["name"].as_str().unwrap().to_owned());
                }
            }
            level = level.into_iter().flat_map(|node| node.children).collect();
        }
        let chromium = &oracle["contents"][name];
        if json!(found) != *chromium {
            wrong.push((name.clone(), format!("Chromium {chromium}, Div {found:?}")));
        }
    }
    finish(
        wrong,
        &[
            ("before-list-item", SPLIT),
            ("nested", SPLIT),
            (
                "list-style-image",
                "Chromium has a marker of two spaces for a picture, Div none",
            ),
            ("marker-image", SILENT),
            ("marker-list-item", SILENT),
            ("no-list", SILENT),
            ("own-increment", SILENT),
        ],
    );
}

const SPLIT: &str = "Chromium has a node for each part of `content`, Div one for them all";
const SILENT: &str = "Chromium names no marker that has a counter or a picture; Div says its text";

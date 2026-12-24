//! Offset metrics (`offset_parent`, `offset_left`, `offset_top`,
//! `offset_width`, `offset_height`) against pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/offset-metrics-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_offset_metrics_oracle.py`, which loads each
//! scenario's markup in headless Chrome and records every element with an id.
//! This test builds the same markup in Div, with the oracle page's style
//! sheet on the document's `html` and `body` (the body has no margin,
//! padding or border, is 300px tall and is a block formatting context), and
//! compares every record. A record listed in `GAPS` must still
//! differ from Chromium; every other record must equal it.
use div::prelude::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/offset-metrics-v1/chromium-linux.json");

/// Records Div does not yet match, as (reason, scenario/step/id). Each comes
/// from style or layout, not from the offset metrics themselves.
const GAPS: &[(&str, &[&str])] = &[
    // div-style rejects the `layout` keyword of `contain` in a style
    // attribute, so the element has no containment.
    (
        "style-contain-literal",
        &["walk/initial/inContain", "walk/scrolled/inContain"],
    ),
    // Chromium rounds a border width between 0 and 1px up to 1px; Div's
    // 0.5px border is 0px wide.
    (
        "style-subpixel-border-width",
        &["rounding/initial/m3", "rounding/initial/flow"],
    ),
    // An inline box with `font-size: 0` and `line-height: 0` is 1px tall in
    // Div and 0px in Chromium.
    (
        "layout-zero-font-inline-height",
        &[
            "inline/initial/wrap",
            "walk/initial/relSpan",
            "walk/scrolled/relSpan",
            "walk/initial/inSpan",
            "walk/scrolled/inSpan",
        ],
    ),
    // Div starts the padded inline box at the end of the second line and
    // its content on the third; Chromium moves the whole box to the third.
    (
        "layout-break-before-inline-start",
        &[
            "inline/initial/padded",
            "inline/initial/p1",
            "inline/initial/ib",
            "inline/initial/empty",
        ],
    ),
    // The `th`'s content is 1px higher than Chromium's middle alignment.
    (
        "layout-table-cell-middle",
        &["walk/initial/inTh", "walk/scrolled/inTh"],
    ),
];

fn document() -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
    )
    .unwrap();
    // The capture script's `PAGE` style sheet.
    document
        .document_element()
        .set_attribute("style", "margin: 0; padding: 0")
        .unwrap();
    document
        .body()
        .set_attribute(
            "style",
            "margin: 0; padding: 0; height: 300px; display: flow-root",
        )
        .unwrap();
    document
}

/// Builds the oracle's markup, which has only elements with double-quoted
/// attributes and no text, under the root. Returns the elements by id.
fn build(document: &Document, markup: &str) -> BTreeMap<String, Element> {
    let mut stack = vec![document.body()];
    let mut ids = BTreeMap::new();
    for piece in markup.split('<').filter(|piece| !piece.is_empty()) {
        let tag = piece.strip_suffix('>').expect("one tag per piece");
        if let Some(name) = tag.strip_prefix('/') {
            let closed = stack.pop().unwrap();
            assert!(stack.len() >= 1, "</{name}> closes the root");
            drop(closed);
            continue;
        }
        let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
        let element = Element::create(document, name).unwrap();
        while let Some((attribute, after)) = rest.trim_start().split_once("=\"") {
            let (value, after) = after.split_once('"').unwrap();
            element.set_attribute(attribute, value).unwrap();
            if attribute == "id" {
                ids.insert(value.to_owned(), element.clone());
            }
            rest = after;
        }
        stack.last().unwrap().append_child(&element).unwrap();
        stack.push(element);
    }
    assert_eq!(stack.len(), 1, "unclosed markup");
    ids
}

/// `[parent, left, top, width, height]`, with the parent's id, `"body"` for
/// the root, or null.
fn record(element: &Element) -> Value {
    let parent = element.offset_parent().unwrap().map(|parent| {
        parent
            .get_attribute("id")
            .unwrap()
            .unwrap_or_else(|| "body".to_owned())
    });
    json!([
        parent,
        element.offset_left().unwrap(),
        element.offset_top().unwrap(),
        element.offset_width().unwrap(),
        element.offset_height().unwrap(),
    ])
}

fn all(document: &Document, ids: &BTreeMap<String, Element>) -> BTreeMap<String, Value> {
    let mut out: BTreeMap<_, _> = ids
        .iter()
        .map(|(id, element)| (id.clone(), record(element)))
        .collect();
    out.insert("body".to_owned(), record(&document.body()));
    out
}

/// Div's records for one scenario, by step.
fn scenario(name: &str, markup: &str) -> BTreeMap<String, BTreeMap<String, Value>> {
    let document = document();
    let ids = build(&document, markup);
    let mut steps = BTreeMap::new();
    let mut initial = all(&document, &ids);
    if name == "walk" {
        let detached = Element::create(&document, "div").unwrap();
        initial.insert("detached".to_owned(), record(&detached));
        steps.insert("initial".to_owned(), initial);
        ids["scroller"].scroll_to(0.0, 30.0).unwrap();
        ids["scroller2"].scroll_to(0.0, 40.0).unwrap();
        steps.insert("scrolled".to_owned(), all(&document, &ids));
    } else {
        steps.insert("initial".to_owned(), initial);
    }
    steps
}

#[test]
fn offset_metrics_match_chromium_except_named_gaps() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    assert_eq!(oracle["viewport"], json!([400, 300]));
    assert!(
        oracle["page"]
            .as_str()
            .unwrap()
            .contains("body { margin: 0; padding: 0; height: 300px; display: flow-root }"),
        "the browser's body no longer matches Div's root"
    );
    let mut failures = Vec::new();
    let mut gaps_seen = 0;
    for (name, chromium) in oracle["scenarios"].as_object().unwrap() {
        let div = scenario(name, chromium["body"].as_str().unwrap());
        let steps = chromium["steps"].as_object().unwrap();
        assert_eq!(
            steps.keys().collect::<Vec<_>>(),
            div.keys().collect::<Vec<_>>(),
            "{name}: steps"
        );
        for (step, records) in steps {
            let ours = &div[step];
            let records = records.as_object().unwrap();
            assert_eq!(
                records.keys().collect::<Vec<_>>(),
                ours.keys().collect::<Vec<_>>(),
                "{name}/{step}: ids"
            );
            for (id, expected) in records {
                let path = format!("{name}/{step}/{id}");
                let actual = &ours[id];
                let gap = GAPS
                    .iter()
                    .find(|(_, paths)| paths.contains(&path.as_str()))
                    .map(|(reason, _)| *reason);
                match gap {
                    Some(reason) => {
                        gaps_seen += 1;
                        if expected == actual {
                            failures.push(format!("{path}: gap {reason} is fixed; remove it"));
                        }
                    }
                    None if expected != actual => {
                        failures.push(format!("{path}: Chromium {expected}, Div {actual}"))
                    }
                    None => {}
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let listed: usize = GAPS.iter().map(|(_, paths)| paths.len()).sum();
    assert_eq!(gaps_seen, listed, "every GAPS path names a captured record");
}

#[test]
fn offset_metrics_ignore_transforms_and_follow_style_changes() {
    // The oracle page's style, but with an `auto` body height: the parent's
    // overflow cannot then give the viewport a vertical scrollbar.
    let document = document();
    document
        .body()
        .set_attribute("style", "margin: 0; padding: 0; display: flow-root")
        .unwrap();
    let ids = build(
        &document,
        "<div id=\"parent\" style=\"position:relative;left:3px;padding:5px;\
         border:2px solid black\"><div id=\"child\" style=\"width:10px;height:4px;\
         margin-left:1.5px\"></div></div>",
    );
    let (parent, child) = (&ids["parent"], &ids["child"]);
    // From the parent's padding edge: its padding and the child's margin,
    // 6.5px, rounded half up.
    assert_eq!(record(child), json!(["parent", 7, 5, 10, 4]));
    assert_eq!(record(parent), json!(["body", 3, 0, 400, 18]));
    parent
        .set_attribute(
            "style",
            "transform:scale(3);padding:5px;border:2px solid black",
        )
        .unwrap();
    assert_eq!(record(child), json!(["parent", 7, 5, 10, 4]));
    assert_eq!(
        record(parent),
        json!(["body", 0, 0, 400, 18]),
        "the transform is ignored"
    );
    // A static parent: offsets come from the root, through its border.
    parent
        .set_attribute("style", "padding:5px;border:2px solid black")
        .unwrap();
    assert_eq!(record(child), json!(["body", 9, 7, 10, 4]));
    parent.detach().unwrap();
    assert_eq!(record(child), json!([null, 0, 0, 0, 0]));
    // The empty body: no offset parent, as wide as the viewport and 0px
    // tall (the S6c oracle's `empty` case, `document-root-v1`, with the
    // body's margins removed).
    assert_eq!(record(&document.body()), json!([null, 0, 0, 400, 0]));
}

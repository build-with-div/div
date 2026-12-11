//! Attribute order (`attribute_names`, `attributes`) against pinned
//! Chromium 147.
//!
//! `tests/fidelity/fixtures/attribute-order-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_attribute_order_oracle.py`. Each scenario is
//! a list of steps on one `div`: set an attribute, remove one, or replace
//! the `div` with one the HTML parser made from markup. After every step
//! Chromium recorded `getAttributeNames()` and `attributes`. This test runs
//! the same steps in Div, where a parsed element's attributes are set in
//! source order as `view!` sets them, and every record must be equal.
use div::prelude::*;
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/attribute-order-v1/chromium-linux.json");

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap())
        .unwrap()
}

/// A `div` with the attributes of the oracle's one-element markup, which
/// has only double-quoted values, set in source order.
fn parse(document: &Document, markup: &str) -> Element {
    let open = markup
        .strip_prefix("<div")
        .and_then(|rest| rest.strip_suffix("></div>"))
        .expect("one div per markup");
    let element = Element::create(document, "div").unwrap();
    let mut rest = open;
    while let Some((name, after)) = rest.trim_start().split_once("=\"") {
        let (value, after) = after.split_once('"').unwrap();
        element.set_attribute(name, value).unwrap();
        rest = after;
    }
    assert!(rest.trim().is_empty(), "unparsed markup {rest:?}");
    element
}

/// `[names, [[name, value], ...]]`, as the capture records it.
fn record(element: &Element) -> Value {
    json!([
        element.attribute_names().unwrap(),
        element
            .attributes()
            .unwrap()
            .into_iter()
            .map(|(name, value)| json!([name, value]))
            .collect::<Vec<_>>(),
    ])
}

#[test]
fn attribute_order_matches_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let scenarios = oracle["scenarios"].as_object().unwrap();
    assert!(!scenarios.is_empty());
    let document = document();
    let mut compared = 0;
    let mut differences = Vec::new();
    for (scenario, data) in scenarios {
        let steps = data["steps"].as_array().unwrap();
        let records = data["records"].as_array().unwrap();
        assert_eq!(steps.len(), records.len(), "{scenario}");
        let mut element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        for (index, (step, expected)) in steps.iter().zip(records).enumerate() {
            let step: Vec<&str> = step
                .as_array()
                .unwrap()
                .iter()
                .map(|part| part.as_str().unwrap())
                .collect();
            match step.as_slice() {
                ["set", name, value] => element.set_attribute(name, value).unwrap(),
                ["remove", name] => {
                    element.remove_attribute(name).unwrap();
                }
                ["parse", markup] => {
                    element.detach().unwrap();
                    element = parse(&document, markup);
                    document.body().append_child(&element).unwrap();
                }
                other => panic!("unknown step {other:?}"),
            }
            let actual = record(&element);
            compared += 1;
            if &actual != expected {
                differences.push(format!(
                    "{scenario}/{index} {step:?}: Div {actual}, Chromium {expected}"
                ));
            }
        }
        element.detach().unwrap();
    }
    assert!(compared > 0);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Div's focus marker is an attribute the engine keeps, which Chromium does
/// not have: it is not listed, though `get_attribute` still reads it. `view!`
/// sets attributes in source order, and a detached element keeps its list.
#[test]
fn engine_markers_are_not_listed_and_view_keeps_source_order() {
    let document = document();
    let button = Element::create(&document, "button").unwrap();
    button.set_attribute("type", "button").unwrap();
    button.set_attribute("ID", "go").unwrap();
    document.body().append_child(&button).unwrap();
    button.focus().unwrap();
    assert_eq!(
        button
            .get_attribute("data-divui-focused")
            .unwrap()
            .as_deref(),
        Some("")
    );
    assert_eq!(button.attribute_names().unwrap(), ["type", "id"]);

    // An author's own `data-divui-` attribute is listed.
    button.set_attribute("data-divui-note", "mine").unwrap();
    assert_eq!(
        button.attribute_names().unwrap(),
        ["type", "id", "data-divui-note"]
    );

    button.detach().unwrap();
    assert_eq!(
        button.attributes().unwrap(),
        [
            ("type".to_owned(), "button".to_owned()),
            ("id".to_owned(), "go".to_owned()),
            ("data-divui-note".to_owned(), "mine".to_owned()),
        ]
    );

    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    app.mount(|| view! { <div zeta="1" alpha="2" mid="3"></div> })
        .unwrap();
    let mounted = app.document().body().first_child().unwrap().unwrap();
    assert_eq!(mounted.attribute_names().unwrap(), ["zeta", "alpha", "mid"]);
}

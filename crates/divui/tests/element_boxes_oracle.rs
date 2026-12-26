//! Which SVG elements have a CSS box, against pinned Chromium 147.
//!
//! The `boxes` section of `tests/fidelity/fixtures/element-names-v1` puts SVG
//! elements, inside an outer `svg` and outside one, into containers of six
//! displays, followed by a 5px `div`. Chromium recorded the container's
//! height and the position of that `div`: only an outer `svg` takes room.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::Namespace;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/element-names-v1/chromium-linux.json");

fn build(document: &Document, parent: &Element, spec: &Value) -> Option<Element> {
    if let Some(text) = spec.as_str() {
        parent.append_text_node(text).unwrap();
        return None;
    }
    let name = spec[1].as_str().unwrap();
    let element = match spec[0].as_str() {
        None => Element::create(document, name),
        Some("svg") => Element::create_ns(document, Namespace::Svg, name),
        Some(other) => panic!("namespace {other}"),
    }
    .unwrap();
    for step in spec[2].as_array().unwrap() {
        assert_eq!(step[0], "set");
        element
            .set_attribute(step[1].as_str().unwrap(), step[2].as_str().unwrap())
            .unwrap();
    }
    parent.append_child(&element).unwrap();
    for child in spec[3].as_array().unwrap() {
        build(document, &element, child);
    }
    Some(element)
}

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap())
        .unwrap()
}

/// The container's height, and the offset of its last child's box.
fn measure(display: &str, contents: impl FnOnce(&Document, &Element)) -> [f64; 3] {
    let document = document();
    let container = Element::create(&document, "div").unwrap();
    container
        .set_attribute(
            "style",
            &format!("position: relative; width: 100px; font: 20px monospace; display: {display}"),
        )
        .unwrap();
    document.body().append_child(&container).unwrap();
    contents(&document, &container);
    let after = build(
        &document,
        &container,
        &serde_json::json!([
            null,
            "div",
            [["set", "style", "width: 5px; height: 5px"]],
            []
        ]),
    )
    .unwrap();
    document.update_all().unwrap();
    let outer = container.bounding_rect().unwrap().unwrap();
    let after = after.bounding_rect().unwrap().unwrap();
    [
        f64::from(outer.height),
        f64::from(after.y - outer.y),
        f64::from(after.x - outer.x),
    ]
}

#[test]
fn only_an_outer_svg_has_a_box() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let rows = oracle["boxes"].as_array().unwrap();
    assert_eq!(rows.len(), 78);
    let mut differences = Vec::new();
    for row in rows {
        let measured = measure(row["container"].as_str().unwrap(), |document, container| {
            for spec in row["tree"].as_array().unwrap() {
                build(document, container, spec);
            }
        });
        let expected = ["height", "after_top", "after_left"].map(|key| row[key].as_f64().unwrap());
        if measured != expected {
            differences.push(format!(
                "{} in {}: {measured:?}, not {expected:?}",
                row["contents"], row["container"]
            ));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}

/// The rule follows the namespace, not the kind: `Element::create` makes an
/// HTML element for `svg`, and static pages build the same node, whose
/// children keep their boxes.
#[test]
fn an_svg_without_the_namespace_keeps_its_childrens_boxes() {
    let child = |namespace: fn(&Document) -> Element| {
        measure("block", move |document, container| {
            let svg = namespace(document);
            svg.set_attribute("style", "display: block").unwrap();
            container.append_child(&svg).unwrap();
            build(
                document,
                &svg,
                &serde_json::json!([null, "div", [["set", "style", "height: 30px"]], []]),
            );
        })
    };
    let html = child(|document| Element::create(document, "svg").unwrap());
    assert_eq!(html, [35.0, 30.0, 0.0]);
    let svg = child(|document| Element::create_ns(document, Namespace::Svg, "svg").unwrap());
    // Its child has no box: the height is that of an outer `svg` without a
    // size, 150px (CSS 2.2, sections 10.3.2 and 10.6.2).
    assert_eq!(svg, [155.0, 150.0, 0.0]);
}

/// Layout leaves the computed display alone, and a later change to the tree
/// lays out again.
#[test]
fn moving_an_element_out_of_an_svg_gives_it_a_box() {
    let document = document();
    let svg = Element::create_ns(&document, Namespace::Svg, "svg").unwrap();
    let shape = Element::create_ns(&document, Namespace::Svg, "g").unwrap();
    let html = Element::create(&document, "div").unwrap();
    html.set_attribute("style", "height: 30px").unwrap();
    document.body().append_child(&svg).unwrap();
    svg.append_child(&shape).unwrap();
    svg.append_child(&html).unwrap();
    document.update_all().unwrap();
    assert_eq!(html.bounding_rect().unwrap(), None);
    assert_eq!(html.computed_style().unwrap().display, Display::Block);
    assert_eq!(shape.computed_style().unwrap().display, Display::Inline);
    document.body().append_child(&html).unwrap();
    document.update_all().unwrap();
    assert_eq!(html.bounding_rect().unwrap().unwrap().height, 30.0);
}

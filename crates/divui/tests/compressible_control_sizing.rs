//! CSS Sizing 3 §5.2.2: cyclic percentage preferred/maximum widths give
//! compressible replaced elements a zero content minimum contribution.

use div::{Document, Element, StylePreset};

fn add(doc: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let child = Element::create(doc, tag).unwrap();
    child.set_attribute("style", style).unwrap();
    parent.append_child(&child).unwrap();
    child
}

fn item_width(container: &str, tag: &str, kind: Option<&str>, sizing: &str) -> f32 {
    let doc = Document::new(400, 300).unwrap();
    doc.set_style_preset(StylePreset::BROWSER).unwrap();
    let body = doc.body();
    let wrapper = match container {
        "grid" => {
            let grid = add(
                &doc,
                &body,
                "div",
                "display:grid; width:1px; grid-template-columns:1fr",
            );
            add(&doc, &grid, "div", "")
        }
        "flex" => {
            let flex = add(&doc, &body, "div", "display:flex; width:1px");
            add(&doc, &flex, "div", "flex:1")
        }
        "table" => {
            let table = add(&doc, &body, "table", "width:1px; border-spacing:0");
            let tbody = add(&doc, &table, "tbody", "");
            let row = add(&doc, &tbody, "tr", "");
            add(&doc, &row, "td", "padding:0")
        }
        _ => unreachable!(),
    };
    let control = add(
        &doc,
        &wrapper,
        tag,
        &format!("margin:0; border:0; padding:0; {sizing}"),
    );
    if let Some(kind) = kind {
        control.set_attribute("type", kind).unwrap();
    }
    if tag == "select" {
        let option = add(&doc, &control, "option", "");
        option.set_text("long option").unwrap();
    }
    wrapper.bounding_rect().unwrap().unwrap().width
}

#[test]
fn percentage_sized_controls_do_not_hold_open_grid_items() {
    check("grid");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_flex_items() {
    check("flex");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_auto_table_columns() {
    check("table");
}

fn check(container: &str) {
    // A definite minimum still wins, even when the preferred size is cyclic.
    assert_eq!(
        item_width(container, "input", None, "width:100%; min-width:8px"),
        8.0
    );
    for (tag, kind) in [
        ("input", None),
        ("input", Some("number")),
        ("input", Some("date")),
        ("input", Some("file")),
        ("input", Some("color")),
        ("select", None),
        ("textarea", None),
        ("progress", None),
        ("meter", None),
    ] {
        assert!(
            item_width(container, tag, kind, "") > 1.0,
            "auto width: {tag} {kind:?}"
        );
        for sizing in ["width:100%", "max-width:100%"] {
            assert_eq!(
                item_width(container, tag, kind, sizing),
                1.0,
                "{tag} {kind:?}; {sizing}"
            );
        }
    }
}

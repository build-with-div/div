//! Pages on which a fuzz target of `fuzz/` found a panic, made small and
//! written out. Each one lays out and paints now.

use div::{Document, Element, Namespace};
use div_style::stylesheet::StyleSheet;

fn append(document: &Document, parent: &Element, name: &str, style: &str) -> Element {
    let element = Element::create(document, name).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// Paint `document`, and once more from nothing: the two must be the same.
fn paint(document: &Document) -> div::Bitmap {
    document.begin_frame(16.0).unwrap();
    let kept = document.render_to_bitmap().unwrap();
    assert!(kept == document.render_fresh_to_bitmap().unwrap());
    kept
}

/// The search for a blend mode inside a group read the style of boxes that
/// belong to no element.
#[test]
fn a_group_with_anonymous_boxes_next_to_a_blend_mode() {
    let document = Document::new(60, 40).unwrap();
    let body = document.body();
    append(
        &document,
        &body,
        "div",
        "height: 5px; mix-blend-mode: multiply",
    );
    let group = append(&document, &body, "div", "opacity: 0.5");
    group.append_text_node("text").unwrap();
    append(&document, &group, "div", "display: table-cell; height: 5px");
    paint(&document);
    // The same, with the blend mode inside.
    append(
        &document,
        &group,
        "div",
        "height: 5px; background: red; mix-blend-mode: multiply",
    );
    paint(&document);
}

/// Collapsed borders of a `<col>` behind the last cell were outside the grid.
#[test]
fn collapsed_borders_with_more_columns_than_cells() {
    let document = Document::new(60, 40).unwrap();
    let table = append(
        &document,
        &document.body(),
        "table",
        "border-collapse: collapse",
    );
    let group = append(&document, &table, "colgroup", "border: 2px solid red");
    for _ in 0..3 {
        append(&document, &group, "col", "border: 1px solid blue");
    }
    let row = append(&document, &append(&document, &table, "tbody", ""), "tr", "");
    append(
        &document,
        &row,
        "td",
        "border: 1px solid; width: 10px; height: 10px",
    );
    paint(&document);
}

/// A style sheet does not reach an element outside the document, and the
/// check of a sampled animation took its style for a wrong one. Put back, the
/// element has the sheet's style.
#[test]
fn an_animation_starts_while_an_element_is_out_of_the_document() {
    let document = Document::new(60, 40).unwrap();
    let body = document.body();
    let animated = append(&document, &body, "div", "height: 5px");
    let away = append(&document, &body, "p", "height: 5px");
    away.detach().unwrap();
    let sheet = StyleSheet::parse(
        "@keyframes grow { from { width: 10px } to { width: 40px } } p { width: 12px }",
    )
    .unwrap();
    document.adopt_stylesheet(&sheet).unwrap();
    animated
        .set_attribute("style", "height: 5px; animation: grow 80ms linear infinite")
        .unwrap();
    paint(&document);
    body.append_child(&away).unwrap();
    paint(&document);
    assert_eq!(away.bounding_rect().unwrap().unwrap().width, 12.0);
}

/// A transition ends when its element is moved in the tree.
#[test]
fn an_element_moved_during_a_transition_has_its_new_style() {
    let document = Document::new(60, 40).unwrap();
    let body = document.body();
    let moved = append(&document, &body, "div", "height: 5px; width: 10px");
    let inside = append(
        &document,
        &moved,
        "p",
        "height: 5px; margin: 0; width: inherit",
    );
    append(&document, &body, "div", "height: 5px");
    document.begin_frame(0.0).unwrap();
    let style = "height: 5px; width: 30px; transition: width 100ms linear";
    moved.set_attribute("style", style).unwrap();
    document.begin_frame(16.0).unwrap();
    document.begin_frame(66.0).unwrap();
    let width = |element: &Element| element.bounding_rect().unwrap().unwrap().width;
    assert_eq!((width(&moved), width(&inside)), (20.0, 20.0));
    body.append_child(&moved).unwrap();
    assert_eq!((width(&moved), width(&inside)), (30.0, 30.0));
    paint(&document);
    assert_eq!((width(&moved), width(&inside)), (30.0, 30.0));
}

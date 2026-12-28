//! Nodes whose styles are equal hold one allocation of it, whatever way the
//! styles came to be equal.

use div_dom::{one_allocation, Document, ElementTag, NodeId};
use div_engine::{Engine, NodeHandle};
use div_geometry::ViewportMetrics;
use div_style::{Color, StyleProperty};

fn viewport(scale: f64) -> ViewportMetrics {
    ViewportMetrics::from_logical_size(300.0, 200.0, scale).unwrap()
}

/// A list of rows, each with an element and its text.
fn list(rows: usize) -> (Engine, Vec<NodeHandle>) {
    let mut engine = Engine::new(viewport(1.0)).unwrap();
    let root = engine.root();
    let rows = (0..rows)
        .map(|row| {
            let handle = engine.create_native_element(ElementTag::Div).unwrap();
            let label = engine.create_native_element(ElementTag::Span).unwrap();
            let text = engine.create_text(format!("Row {row}")).unwrap();
            engine.append_child(label, text).unwrap();
            engine.append_child(handle, label).unwrap();
            engine.append_child(root, handle).unwrap();
            handle
        })
        .collect();
    (engine, rows)
}

/// The nodes `depth` first children below the rows.
fn below(document: &Document, depth: usize) -> Vec<NodeId> {
    let rows = document.children(document.root());
    rows.map(|row| (0..depth).fold(row, |node, _| document.node(node).first_child))
        .collect()
}

fn assert_shared(engine: &Engine) {
    let document = engine.native_document();
    for depth in 0..3 {
        let nodes = below(document, depth);
        let first = &document.node(nodes[0]).style;
        for node in &nodes[1..] {
            let style = &document.node(*node).style;
            assert!(one_allocation(style, first), "depth {depth}, {node:?}");
        }
    }
}

#[test]
fn the_rows_of_a_list_share_their_styles_at_every_scale() {
    let (mut engine, _) = list(20);
    assert_shared(&engine);
    engine.scene().unwrap();
    assert_shared(&engine);
    for scale in [1.25, 2.0, 1.0] {
        engine.set_viewport(viewport(scale)).unwrap();
        engine.scene().unwrap();
        assert_shared(&engine);
    }
}

#[test]
fn a_row_that_changes_leaves_the_others_as_they_are() {
    let (mut engine, rows) = list(5);
    engine.scene().unwrap();
    engine
        .set_property(rows[2], StyleProperty::Color, Color::RED.into())
        .unwrap();
    engine.scene().unwrap();
    let document = engine.native_document();
    for depth in 0..3 {
        let colors: Vec<_> = below(document, depth)
            .iter()
            .map(|node| document.node(*node).style.color == Color::RED)
            .collect();
        assert_eq!(colors, [false, false, true, false, false], "depth {depth}");
    }
    engine
        .set_property(rows[2], StyleProperty::Color, Color::BLACK.into())
        .unwrap();
    engine.scene().unwrap();
    assert_shared(&engine);
}

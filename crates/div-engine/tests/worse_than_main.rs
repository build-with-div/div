//! Pages that looked worse on the shared branch than before it, reduced to the
//! boxes that moved. The expected places come from the recorded Chromium frames
//! of the WPT pages named in each test.

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_text::FontCollection;

fn engine() -> Engine {
    Engine::new_with_font_collection(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap()
}

fn element(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, css: &str) -> NodeHandle {
    let node = engine.create_native_element(tag).unwrap();
    engine.set_attribute(node, "style", css).unwrap();
    engine.append_child(parent, node).unwrap();
    node
}

fn text(engine: &mut Engine, parent: NodeHandle, text: &str) {
    let node = engine.create_text(text).unwrap();
    engine.append_child(parent, node).unwrap();
}

fn place(engine: &mut Engine, node: NodeHandle) -> (f32, f32) {
    let bounds = engine.bounds(node).unwrap().expect("the box is laid out");
    (bounds.x, bounds.y)
}

/// `css-position/static-position/vlr-rtl-rtl.html` and its multicol variant:
/// the frame shows the positioned box over the red text that follows it.
#[test]
fn a_static_position_moves_with_its_relative_inline_in_vertical_lines() {
    for (mode, direction) in [
        ("vertical-lr", "ltr"),
        ("vertical-lr", "rtl"),
        ("vertical-rl", "ltr"),
        ("vertical-rl", "rtl"),
    ] {
        let mut engine = engine();
        let root = engine.root();
        let block = element(
            &mut engine,
            root,
            ElementTag::Div,
            &format!(
                "display: block; position: relative; writing-mode: {mode}; direction: {direction}; \
                 width: 100px; height: 80px; font: 16px/1 Ahem"
            ),
        );
        text(&mut engine, block, "X");
        let span = element(
            &mut engine,
            block,
            ElementTag::Span,
            "position: relative; left: 15px; bottom: 20px",
        );
        text(&mut engine, span, "X");
        let positioned = element(&mut engine, span, ElementTag::Span, "position: absolute");
        text(&mut engine, positioned, "XX");
        let red = element(&mut engine, span, ElementTag::Span, "color: red");
        text(&mut engine, red, "XX");
        let expected = place(&mut engine, red);
        assert_eq!(place(&mut engine, positioned), expected, "{mode} {direction}");
    }
}

fn size(engine: &mut Engine, node: NodeHandle) -> (f32, f32, f32, f32) {
    let b = engine.bounds(node).unwrap().expect("the box is laid out");
    (b.x, b.y, b.width, b.height)
}

/// Scenario `inline` of `offset-metrics-v1`: the capture's rectangles, here
/// from the block's corner.
#[test]
fn an_inline_box_without_a_font_size_has_no_height_and_breaks_before_its_padding() {
    let mut engine = engine();
    let root = engine.root();
    let para = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: block; position: relative; width: 120px; font-size: 0; line-height: 0",
    );
    let block = |width: &str, height: &str| {
        format!("display: inline-block; width: {width}; height: {height}")
    };
    let lead = element(&mut engine, para, ElementTag::Span, &block("30px", "10px"));
    let wrap = element(&mut engine, para, ElementTag::Span, "");
    let w1 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "10px"));
    let w2 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "12px"));
    let w3 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "10px"));
    let padded = element(
        &mut engine,
        para,
        ElementTag::Span,
        "padding: 2px 3px; border: 1px solid black; margin-left: 4px",
    );
    let p1 = element(&mut engine, padded, ElementTag::Span, &block("20px", "8px"));
    let lines: Vec<_> = engine
        .client_rects(wrap)
        .unwrap()
        .iter()
        .map(|b| (b.x, b.y, b.width, b.height))
        .collect();
    assert_eq!(lines, [(30.0, 10.0, 50.0, 0.0), (0.0, 22.0, 100.0, 0.0)]);
    let seen = [para, lead, w1, w2, w3, padded, p1].map(|node| size(&mut engine, node));
    let expected = [
        (0.0, 0.0, 120.0, 30.0),
        (0.0, 0.0, 30.0, 10.0),
        (30.0, 0.0, 50.0, 10.0),
        (0.0, 10.0, 50.0, 12.0),
        (50.0, 12.0, 50.0, 10.0),
        (4.0, 27.0, 28.0, 6.0),
        (8.0, 22.0, 20.0, 8.0),
    ];
    assert_eq!(seen, expected);
}

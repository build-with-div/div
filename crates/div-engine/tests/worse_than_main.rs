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

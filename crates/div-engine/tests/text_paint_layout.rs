//! A text fragment keeps the style of its text, so a new text color makes
//! layout run again, and with it the frame. What only the box paints doesn't.

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::{Color, StyleProperty};

/// How many times layout ran for the frame after `property` turned red.
fn layouts_after(property: StyleProperty) -> u64 {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(160.0, 120.0, 1.0).unwrap()).unwrap();
    let paragraph: NodeHandle = engine.create_native_element(ElementTag::Div).unwrap();
    // Opaque before and after: a box that becomes opaque is laid out again.
    engine
        .set_property(
            paragraph,
            StyleProperty::BackgroundColor,
            Color::WHITE.into(),
        )
        .unwrap();
    let text = engine.create_text("text").unwrap();
    engine.append_child(paragraph, text).unwrap();
    let root = engine.root();
    engine.append_child(root, paragraph).unwrap();
    engine.update().unwrap();
    let before = engine.stats().layouts;
    engine
        .set_property(paragraph, property, Color::RED.into())
        .unwrap();
    engine.update().unwrap();
    engine.stats().layouts - before
}

#[test]
fn a_text_color_is_an_input_of_layout_and_a_background_is_not() {
    assert_eq!(layouts_after(StyleProperty::Color), 1);
    assert_eq!(layouts_after(StyleProperty::BackgroundColor), 0);
}

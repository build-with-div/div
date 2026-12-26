//! Text is painted in the style its node has now, so a new text color asks
//! for a new recording and for no layout.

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
fn a_new_color_needs_no_layout() {
    assert_eq!(layouts_after(StyleProperty::Color), 0);
    assert_eq!(layouts_after(StyleProperty::BackgroundColor), 0);
}

/// A class whose rule sets `declaration`, on an element with text, a border
/// and a background.
fn layouts_after_rule(declaration: &str) -> u64 {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(160.0, 120.0, 1.0).unwrap()).unwrap();
    let (sheet, report) = div_style::stylesheet::StyleSheet::from_css(&format!(
        "div {{ background-color: white; border: 1px solid; font-size: 20px; padding: 4px }} \
         .on {{ {declaration} }}"
    ));
    assert!(report.is_empty(), "{report}");
    engine.adopt_style_sheet(&sheet).unwrap();
    let outer = engine.create_native_element(ElementTag::Div).unwrap();
    let inner = engine.create_native_element(ElementTag::Span).unwrap();
    let text = engine.create_text("text").unwrap();
    engine.append_child(inner, text).unwrap();
    engine.append_child(outer, inner).unwrap();
    let root = engine.root();
    engine.append_child(root, outer).unwrap();
    engine.update().unwrap();
    let before = (engine.stats().layouts, engine.stats().paints);
    engine.set_attribute(outer, "class", "on").unwrap();
    engine.update().unwrap();
    assert_eq!(engine.stats().paints, before.1 + 1, "{declaration}");
    engine.stats().layouts - before.0
}

#[test]
fn a_rule_that_only_paints_needs_no_layout() {
    for declaration in [
        "color: red",
        "color: rgb(0 0 0 / 0.5)",
        "background-color: yellow",
        "text-decoration: underline",
        "text-shadow: 1px 1px red",
        "-webkit-text-fill-color: red",
        "border-color: red",
        "outline: 2px solid red",
        "box-shadow: 0 0 4px red",
        "visibility: hidden",
    ] {
        assert_eq!(layouts_after_rule(declaration), 0, "{declaration}");
    }
    assert_eq!(layouts_after_rule("padding: 8px"), 1);
}

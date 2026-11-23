//! Width at the midpoint of an animation between calc() values. The expected
//! widths were measured in pinned Chromium 147 with `Element.animate` on the
//! same tree: a 300 by 200 px parent, font size 16 px, paused at 50 of 100 ms.

use div_dom::ElementTag;
use div_engine::{AnimationTimeline, Engine};
use div_geometry::ViewportMetrics;
use div_style::{
    parse_literal, AnimationOptions, FillMode, Keyframes, LengthValue, PropertyKeyframes,
    StyleProperty, StyleValue,
};

fn width(text: &str) -> StyleValue {
    parse_literal(StyleProperty::Width, text).unwrap()
}

fn midpoint(from: &str, to: &str) -> f32 {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap()).unwrap();
    let parent = engine.create_native_element(ElementTag::Div).unwrap();
    engine
        .set_property(parent, StyleProperty::Width, LengthValue::px(300.0).into())
        .unwrap();
    engine
        .set_property(parent, StyleProperty::Height, LengthValue::px(200.0).into())
        .unwrap();
    engine.append_child(engine.root(), parent).unwrap();
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine
        .set_property(node, StyleProperty::Height, LengthValue::px(10.0).into())
        .unwrap();
    engine.append_child(parent, node).unwrap();
    let frames = PropertyKeyframes::typed(
        StyleProperty::Width,
        Keyframes::from_values(width(from), width(to)),
    )
    .unwrap();
    let options = AnimationOptions {
        duration_ms: 100.0,
        fill: FillMode::Both,
        ..AnimationOptions::default()
    };
    engine
        .animate(node, frames, options, AnimationTimeline::Document)
        .unwrap();
    engine.set_animation_time(50.0).unwrap();
    engine.bounds(node).unwrap().unwrap().width
}

#[test]
fn calc_sizes_interpolate_as_in_chromium() {
    for (from, to, chromium) in [
        ("calc(50% + 10px)", "100px", 130.0),
        ("100px", "calc(50% + 10px)", 130.0),
        ("calc(1em + 10%)", "calc(2em + 30%)", 84.0),
        ("calc(10% - 100px)", "calc(10% - 100px)", 0.0),
        ("calc(10% - 100px)", "100px", 15.0),
        ("50%", "calc(100% - 20px)", 215.0),
        ("calc(2em)", "10px", 21.0),
    ] {
        assert_eq!(midpoint(from, to), chromium, "{from} -> {to}");
    }
}

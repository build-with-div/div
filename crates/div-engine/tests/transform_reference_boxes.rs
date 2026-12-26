#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use div_dom::ElementTag;
use div_engine::{Engine, ViewportMetrics};
use div_style::{Display, LengthValue, StyleProperty, TransformList, TransformOperation};

#[path = "support/device_pixel_boxes.rs"]
mod recorded;

fn axis(rect: div_compositor::SceneRect) -> (f32, f32) {
    (rect.x, rect.width)
}

/// The recorded x and width.
fn recorded_axis(scale: f64, step: &str) -> (f32, f32) {
    let [x, _, width, _] = recorded::bounds(scale, "transforms", step);
    (x, width)
}

#[test]
fn transform_only_updates_refresh_actual_box_geometry_without_relayout_or_idle_work() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(400.0, 200.0, scale).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Display, Display::Block.into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::px(100.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::px(40.0).into())
            .unwrap();
        engine.scene().unwrap();
        let before = engine.stats();
        engine
            .set_property(
                node,
                StyleProperty::Transform,
                TransformList(vec![TransformOperation::Translate(
                    LengthValue::percent(50.0),
                    LengthValue::px(0.0),
                )])
                .into(),
            )
            .unwrap();
        engine.scene().unwrap();
        let after = engine.stats();
        assert_eq!(after.layouts, before.layouts);
        let rect = engine.bounds(node).unwrap().unwrap();
        assert_eq!(axis(rect), recorded_axis(scale, "half"));
        engine
            .set_property(node, StyleProperty::Width, LengthValue::px(200.0).into())
            .unwrap();
        engine.scene().unwrap();
        let rect = engine.bounds(node).unwrap().unwrap();
        assert_eq!(axis(rect), recorded_axis(scale, "half_resized"));
        let settled = engine.stats();
        engine.scene().unwrap();
        assert_eq!(engine.stats().layouts, settled.layouts);
        assert_eq!(engine.stats().paints, settled.paints);
    }
}

#[test]
fn legacy_renderer_mutation_updates_native_source_and_repeated_setter_keeps_zero_work() {
    use div_style::{RendererStyleValue, Transform2D};
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(400.0, 200.0, scale).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::px(100.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::px(40.0).into())
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::Transform,
                TransformList(vec![TransformOperation::Rotate3d {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                    degrees: 45.0,
                }])
                .into(),
            )
            .unwrap();
        engine.scene().unwrap();
        let matrix = Transform2D {
            e: 30.0,
            ..Transform2D::IDENTITY
        };
        engine
            .set_renderer_style(node, RendererStyleValue::Transform(matrix))
            .unwrap();
        engine.scene().unwrap();
        let source = engine
            .computed_style(node)
            .unwrap()
            .native_transform
            .as_ref()
            .unwrap();
        assert_eq!(
            source,
            &TransformList(vec![TransformOperation::Matrix(matrix)])
        );
        let x = engine.bounds(node).unwrap().unwrap().x;
        assert_eq!(x, recorded_axis(scale, "matrix").0);
        let settled = engine.stats();
        engine
            .set_renderer_style(node, RendererStyleValue::Transform(matrix))
            .unwrap();
        engine.scene().unwrap();
        assert_eq!(engine.stats().layouts, settled.layouts);
        assert_eq!(engine.stats().paints, settled.paints);
        engine
            .set_renderer_style(node, RendererStyleValue::Transform(Transform2D::IDENTITY))
            .unwrap();
        engine.scene().unwrap();
        assert!(!engine.computed_style(node).unwrap().has_transform());
        assert_eq!(engine.bounds(node).unwrap().unwrap().x, 0.0);
    }
}

//! The `<canvas>` element against pinned Chromium 147: bitmap size, reset,
//! clone and slot lifetime (RFC 0008 §2). The expected values are the `state`
//! key of `tests/fidelity/fixtures/canvas-element-v1/chromium-<platform>.json`.

#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use div_canvas::CanvasStyleValue;
use div_dom::{CanvasSlotId, ElementTag, ReplacedContent, ReplacedResourceKind};
use div_engine::{Engine, EngineError, NodeHandle, RendererNodeState, ViewportMetrics};
use serde_json::Value;

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(120.0, 80.0, 1.0).unwrap()).unwrap()
}

fn oracle_state() -> Value {
    let platform = if cfg!(windows) { "windows" } else { "linux" };
    let path = format!(
        "{}/../../tests/fidelity/fixtures/canvas-element-v1/chromium-{platform}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let oracle: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle["state"].clone()
}

/// The oracle's `make`: a filled canvas with a changed fill style and transform.
fn make(engine: &mut Engine, attributes: &[(&str, &str)]) -> NodeHandle {
    let canvas = engine.create_element(ElementTag::Canvas).unwrap();
    for (name, value) in attributes {
        engine.set_attribute(canvas, *name, *value).unwrap();
    }
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    let (width, height) = (f64::from(context.width()), f64::from(context.height()));
    context.set_fill_style("#f00");
    context.fill_rect(0.0, 0.0, width, height);
    context.set_fill_style("#123456");
    context.translate(1.0, 0.0);
    canvas
}

fn first_pixel_alpha(engine: &mut Engine, canvas: NodeHandle) -> u8 {
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    context.get_image_data(0, 0, 1, 1).unwrap().data()[3]
}

fn assert_observed(engine: &mut Engine, canvas: NodeHandle, expected: &Value, case: &str) {
    let kept = first_pixel_alpha(engine, canvas) != 0;
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    assert_eq!(
        i64::from(context.width()),
        expected["width"].as_i64().unwrap(),
        "{case}"
    );
    assert_eq!(
        i64::from(context.height()),
        expected["height"].as_i64().unwrap(),
        "{case}"
    );
    assert_eq!(kept, expected["kept"].as_bool().unwrap(), "{case}");
    assert_eq!(
        context.fill_style(),
        CanvasStyleValue::Color(expected["fillStyle"].as_str().unwrap().to_owned()),
        "{case}"
    );
    assert_eq!(
        context.get_transform()[4] != 0.0,
        expected["translated"].as_bool().unwrap(),
        "{case}"
    );
}

#[test]
fn default_size_is_chromiums() {
    let expected = oracle_state()["default_size"].clone();
    let mut engine = engine();
    let canvas = engine.create_element(ElementTag::Canvas).unwrap();
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    assert_eq!(i64::from(context.width()), expected[0].as_i64().unwrap());
    assert_eq!(i64::from(context.height()), expected[1].as_i64().unwrap());
}

#[test]
fn size_attributes_parse_as_chromium_parses_them() {
    let state = oracle_state();
    for (name, key) in [("width", "width_attribute"), ("height", "height_attribute")] {
        let cases = state[key].as_array().unwrap();
        assert_eq!(cases.len(), 16);
        for case in cases {
            let value = case[0].as_str().unwrap();
            let expected = case[1].as_i64().unwrap();
            let mut engine = engine();
            let canvas = engine.create_element(ElementTag::Canvas).unwrap();
            engine.set_attribute(canvas, name, value).unwrap();
            match engine.canvas_context_2d(canvas, true).unwrap() {
                Some(context) => {
                    let actual = if name == "width" {
                        context.width()
                    } else {
                        context.height()
                    };
                    assert_eq!(i64::from(actual), expected, "{name}={value:?}");
                }
                // Past Chromium's size limits the context is lost.
                None => assert!(expected > 65535, "{name}={value:?} lost at {expected}"),
            }
        }
    }
}

#[test]
fn resets_are_chromiums() {
    let state = oracle_state();
    let reset = &state["reset"];
    let sized: &[(&str, &str)] = &[("width", "4"), ("height", "4")];
    type Change = fn(&mut Engine, NodeHandle);
    let cases: [(&str, &[(&str, &str)], Change); 7] = [
        ("set_width_same", sized, |e, c| {
            e.set_attribute(c, "width", "4").unwrap();
        }),
        ("set_uppercase_width_same", sized, |e, c| {
            e.set_attribute(c, "WIDTH", "4").unwrap();
        }),
        // `canvas.width = canvas.width` reflects to the attribute.
        ("assign_width_same", sized, |e, c| {
            e.set_attribute(c, "width", "4").unwrap();
        }),
        ("set_height_same", sized, |e, c| {
            e.set_attribute(c, "height", "4").unwrap();
        }),
        ("remove_height_present", sized, |e, c| {
            assert!(e.remove_attribute(c, "height").unwrap());
        }),
        ("remove_width_absent", &[("height", "4")], |e, c| {
            assert!(!e.remove_attribute(c, "width").unwrap());
        }),
        ("set_unrelated", sized, |e, c| {
            e.set_attribute(c, "title", "x").unwrap();
        }),
    ];
    assert_eq!(reset.as_object().unwrap().len(), cases.len());
    for (case, attributes, change) in cases {
        let mut engine = engine();
        let canvas = make(&mut engine, attributes);
        change(&mut engine, canvas);
        assert_observed(&mut engine, canvas, &reset[case], case);
    }
}

#[test]
fn a_clone_is_blank_and_independent() {
    let expected = oracle_state()["clone"].clone();
    let mut engine = engine();
    let source = make(&mut engine, &[("width", "4"), ("height", "4")]);
    let clone = engine.clone_subtree(source).unwrap();
    assert_ne!(source, clone);
    let blank = first_pixel_alpha(&mut engine, clone) == 0;
    assert_eq!(blank, expected["blank"].as_bool().unwrap());
    let context = engine.canvas_context_2d(clone, true).unwrap().unwrap();
    assert_eq!(
        i64::from(context.width()),
        expected["size"][0].as_i64().unwrap()
    );
    assert_eq!(
        i64::from(context.height()),
        expected["size"][1].as_i64().unwrap()
    );
    context.clear_rect(0.0, 0.0, 4.0, 4.0);
    assert_eq!(
        first_pixel_alpha(&mut engine, source) != 0,
        expected["source_kept_after_clone_cleared"]
            .as_bool()
            .unwrap()
    );
}

#[test]
fn a_canvas_has_one_context() {
    let expected = oracle_state()["context"].clone();
    assert_eq!(expected["same_object"], true);
    let mut engine = engine();
    let canvas = engine.create_element(ElementTag::Canvas).unwrap();
    let first: *const _ = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    let second: *const _ = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    assert_eq!(first, second);
}

#[test]
fn an_empty_canvas_has_a_working_context_and_no_pixels() {
    let mut engine = engine();
    let canvas = make(&mut engine, &[("width", "0")]);
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    assert_eq!((context.width(), context.height()), (0, 150));
    assert!(context.image_data().is_empty());
    assert_eq!(
        context.get_image_data(-1, 0, 3, 1).unwrap().data(),
        &[0; 12]
    );
}

#[test]
fn a_context_past_the_size_limit_is_lost_and_restored() {
    let mut engine = engine();
    let canvas = make(&mut engine, &[("width", "4"), ("height", "4")]);
    engine.set_attribute(canvas, "width", "65536").unwrap();
    assert!(engine.canvas_context_2d(canvas, true).unwrap().is_none());
    engine.set_attribute(canvas, "width", "8").unwrap();
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    assert_eq!((context.width(), context.height()), (8, 4));
    assert_eq!(
        context.fill_style(),
        CanvasStyleValue::Color("#000000".to_owned())
    );
    assert_eq!(first_pixel_alpha(&mut engine, canvas), 0);
}

#[test]
fn a_removed_canvas_frees_its_slot_for_a_blank_one() {
    let mut engine = engine();
    let old = make(&mut engine, &[("width", "4"), ("height", "4")]);
    engine.remove(old).unwrap();
    assert!(engine.canvas_context_2d(old, true).is_err());
    let new = engine.create_element(ElementTag::Canvas).unwrap();
    let context = engine.canvas_context_2d(new, true).unwrap().unwrap();
    assert_eq!((context.width(), context.height()), (300, 150));
    assert_eq!(first_pixel_alpha(&mut engine, new), 0);
}

fn transparent_canvas() -> RendererNodeState {
    RendererNodeState::Replaced(Some(ReplacedContent {
        resource: ReplacedResourceKind::TransparentCanvas,
        intrinsic_width: Some(40.0),
        intrinsic_height: Some(30.0),
        intrinsic_ratio: None,
    }))
}

#[test]
fn overwriting_the_replaced_content_releases_the_slot() {
    let mut engine = engine();
    let canvas = make(&mut engine, &[]);
    engine
        .set_renderer_node_state(canvas, transparent_canvas())
        .unwrap();
    assert!(engine.canvas_context_2d(canvas, true).is_err());

    let mut engine = self::engine();
    let canvas = make(&mut engine, &[]);
    let image = engine.register_image_resource("a", "image/png", "b", vec![0_u8]);
    engine.set_image_resource(canvas, image, None).unwrap();
    assert!(engine.canvas_context_2d(canvas, true).is_err());
}

/// 140 generated WPT canvases set `width` or `height` after
/// `TransparentCanvas`, and their measured size must stand.
#[test]
fn size_attributes_leave_a_transparent_canvas_alone() {
    let mut engine = engine();
    let canvas = engine.create_element(ElementTag::Canvas).unwrap();
    engine
        .set_renderer_node_state(canvas, transparent_canvas())
        .unwrap();
    engine.set_attribute(canvas, "width", "7").unwrap();
    assert!(engine.canvas_context_2d(canvas, true).is_err());
}

#[test]
fn a_forged_slot_is_rejected() {
    let mut engine = engine();
    let first = engine.create_element(ElementTag::Canvas).unwrap();
    let second = engine.create_element(ElementTag::Canvas).unwrap();
    for forged in [0, 999] {
        let state = RendererNodeState::Replaced(Some(ReplacedContent {
            resource: ReplacedResourceKind::Canvas(CanvasSlotId::new(forged)),
            intrinsic_width: Some(4.0),
            intrinsic_height: Some(4.0),
            intrinsic_ratio: None,
        }));
        assert!(matches!(
            engine.set_renderer_node_state(second, state),
            Err(EngineError::UnknownResource)
        ));
    }
    assert!(engine.canvas_context_2d(first, true).unwrap().is_some());
    assert!(engine.canvas_context_2d(second, true).unwrap().is_some());
}

#[test]
fn another_element_has_no_canvas_context() {
    let mut engine = engine();
    let element = engine.create_element(ElementTag::Div).unwrap();
    assert!(matches!(
        engine.canvas_context_2d(element, true),
        Err(EngineError::InvalidInput(_))
    ));
}

#[test]
fn texts_that_change_every_frame_do_not_pile_up() {
    let mut engine = engine();
    let canvas = make(&mut engine, &[("width", "40"), ("height", "20")]);
    let root = engine.root();
    engine.append_child(root, canvas).unwrap();
    for frame in 0..200 {
        let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
        context.fill_text(&format!("t{frame}"), 0.0, 10.0, None);
        context.measure_text(&format!("m{frame}"));
        engine.scene().unwrap();
    }
    let context = engine.canvas_context_2d(canvas, true).unwrap().unwrap();
    let kept = context.cached_text_count();
    assert!(kept <= 6, "{kept} texts kept");
}

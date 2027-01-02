//! Linux Chrome 147, captured by tools/qualification/capture_line_and_control_oracle.py.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::{
    EngineOptions, HeadlessApp, LogicalSize, Modifiers, MouseButton, Point, StylePreset,
    ViewportMetrics,
};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/line-and-control-v1/linux.json"
    ))
    .unwrap()
}

fn child(doc: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let element = Element::create(doc, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn unclamped_ruby_reserves_space_on_the_annotation_side() {
    let records = fixture();
    let cases = records["ruby"].as_array().unwrap();
    assert_eq!(cases.len(), 40);
    let mut problems = Vec::new();
    for group in cases.chunks_exact(10) {
        let scale = group[0]["scale"].as_f64().unwrap();
        let mut app = HeadlessApp::with_options(
            ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap(),
            EngineOptions::default(),
        )
        .unwrap();
        let doc = app.document().clone();
        doc.set_style_preset(StylePreset::BROWSER).unwrap();
        doc.register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            ),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
        let mut rows = Vec::new();
        for case in group {
            let block = child(
                &doc,
                &doc.body(),
                "div",
                &format!("font:{}px Ahem", case["size"]),
            );
            let ruby = child(
                &doc,
                &block,
                "ruby",
                &format!("ruby-position:{}", case["side"].as_str().unwrap()),
            );
            ruby.set_text("Line").unwrap();
            let rt = child(&doc, &ruby, "rt", "");
            rt.set_text("ruby").unwrap();
            rows.push((block, rt));
        }
        app.run_until_idle().unwrap();
        for (case, (block, rt)) in group.iter().zip(rows) {
            for (element, key) in [(block, "height"), (rt, "rt")] {
                let actual = element.bounding_rect().unwrap().unwrap().height;
                let expected = case[key].as_f64().unwrap();
                // Compare in 1/64 device pixel layout units, before CSS float conversion.
                let units = |n: f64| (n * scale * 64.0).round();
                if units(f64::from(actual)) != units(expected) {
                    problems.push(format!("{case} {key}: {actual}"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn inline_blocks_in_ruby_touch_without_a_font_descent_between_them() {
    let mut app = TestApp::new(LogicalSize::new(180.0, 160.0)).style_preset(StylePreset::BROWSER);
    let doc = app.document().clone();
    let block = child(
        &doc,
        &doc.body(),
        "div",
        "width:100px;height:60px;column-count:1;column-fill:auto",
    );
    let ruby = child(&doc, &block, "ruby", "");
    let style = "display:inline-block;width:100px;height:50px;background:green";
    let base = child(&doc, &ruby, "div", style);
    let rt = child(&doc, &ruby, "rt", "");
    let annotation = child(&doc, &rt, "div", style);
    app.advance_frame(16.0);
    let base = base.bounding_rect().unwrap().unwrap();
    let annotation = annotation.bounding_rect().unwrap().unwrap();
    assert_eq!(base.y, annotation.y + annotation.height);
}

#[test]
fn explicit_leading_can_fit_the_annotation_without_growing_the_line() {
    let mut app = TestApp::new(LogicalSize::new(200.0, 120.0)).style_preset(StylePreset::BROWSER);
    let doc = app.document().clone();
    doc.register_font_face(
        std::sync::Arc::<[u8]>::from(include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice()),
        FontFaceDescriptor::new("Ahem"),
    )
    .unwrap();
    let block = child(&doc, &doc.body(), "div", "font:16px/32px Ahem");
    let ruby = child(&doc, &block, "ruby", "");
    ruby.set_text("Line").unwrap();
    child(&doc, &ruby, "rt", "line-height:32px")
        .set_text("ruby")
        .unwrap();
    app.advance_frame(16.0);
    assert_eq!(block.bounding_rect().unwrap().unwrap().height, 32.0);
}

#[test]
fn outline_is_above_flow_and_scrollbars_but_below_positioned_children() {
    let records = fixture();
    let cases = records["outlines"].as_array().unwrap();
    assert_eq!(cases.len(), 60);
    let mut app = TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
    let doc = app.document().clone();
    doc.body()
        .set_attribute("style", "margin:0;background:white")
        .unwrap();
    for case in cases {
        let owner = child(&doc, &doc.body(), "div", case["box"].as_str().unwrap());
        child(&doc, &owner, "div", case["child"].as_str().unwrap());
    }
    app.advance_frame(16.0);
    let bitmap = doc.render_to_bitmap().unwrap();
    let mut problems = Vec::new();
    for case in cases {
        let x = case["x"].as_u64().unwrap() as usize;
        let y = case["y"].as_u64().unwrap() as usize;
        let red = |left: usize, top: usize, width: usize, height: usize| {
            (y + top..y + top + height).any(|row| {
                (x + left..x + left + width).any(|col| {
                    let i = row * bitmap.stride() + col * 4;
                    bitmap.pixels()[i] > bitmap.pixels()[i + 2].saturating_add(32)
                })
            })
        };
        if case["over_child"] != red(10, 0, 30, 7)
            || case["over_bar"]
                .as_bool()
                .is_some_and(|expected| expected != red(53, 10, 7, 40))
        {
            problems.push(format!(
                "{case} child={} bar={}",
                red(10, 0, 30, 7),
                red(53, 10, 7, 40)
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} cases differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn positioned_content_scrolls_inside_the_rounded_clip_while_the_outline_stays_fixed() {
    let mut app = TestApp::new(LogicalSize::new(100.0, 100.0)).style_preset(StylePreset::BROWSER);
    let doc = app.document().clone();
    doc.body()
        .set_attribute("style", "margin:0;background:white")
        .unwrap();
    let owner = child(
        &doc,
        &doc.body(),
        "div",
        "position:absolute;left:10px;top:10px;width:60px;height:60px;overflow:hidden;\
         border-radius:15px;outline:4px solid red;outline-offset:-6px",
    );
    child(&doc, &owner, "div", "height:80px");
    child(
        &doc,
        &owner,
        "div",
        "position:relative;height:24px;background:#0f0",
    );
    child(&doc, &owner, "div", "height:60px");
    for scroll in [0, 80, 0] {
        app.advance_frame(16.0);
        owner.scroll_to(0.0, f64::from(scroll)).unwrap();
        app.advance_frame(16.0);
        let bitmap = doc.render_to_bitmap().unwrap();
        let rgb = |x: usize, y: usize| {
            let i = y * bitmap.stride() + x * 4;
            &bitmap.pixels()[i..i + 3]
        };
        let red = [255, 0, 0];
        assert_eq!(rgb(40, 14), if scroll == 0 { red } else { [0, 255, 0] });
        assert_eq!(rgb(40, 66), red);
        assert_eq!(rgb(10, 10), [255, 255, 255]);
    }
}

#[test]
fn positioned_grandchild_keeps_its_one_axis_clip_above_the_outline() {
    for axis in ["x", "y"] {
        let mut app =
            TestApp::new(LogicalSize::new(160.0, 160.0)).style_preset(StylePreset::BROWSER);
        let doc = app.document().clone();
        doc.body()
            .set_attribute("style", "margin:20px;background:white")
            .unwrap();
        let owner = child(
            &doc,
            &doc.body(),
            "div",
            "width:50px;height:50px;outline:3px solid black",
        );
        let clip = child(
            &doc,
            &owner,
            "div",
            &format!("width:50px;height:50px;overflow-{axis}:clip;background:black"),
        );
        child(
            &doc,
            &clip,
            "div",
            "position:relative;width:100px;height:100px;background:blue;opacity:.5",
        );
        app.advance_frame(16.0);
        let bitmap = doc.render_to_bitmap().unwrap();
        let blue = |x: usize, y: usize| bitmap.pixels()[y * bitmap.stride() + x * 4 + 2];
        // The unclipped axis crosses the black outline. The clipped axis stops at it.
        assert_eq!(blue(40, 71), if axis == "x" { 128 } else { 0 });
        assert_eq!(blue(71, 40), if axis == "y" { 128 } else { 0 });
    }
}

#[test]
fn fractional_resize_grips_match_chrome_on_both_sides() {
    let records = fixture();
    let cases = records["grips"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    let mut app = HeadlessApp::with_options(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.25).unwrap(),
        EngineOptions::default(),
    )
    .unwrap();
    let doc = app.document().clone();
    doc.set_style_preset(StylePreset::BROWSER).unwrap();
    for case in cases {
        child(&doc, &doc.body(), "div", case["style"].as_str().unwrap());
    }
    app.run_until_idle().unwrap();
    let bitmap = doc.render_to_bitmap().unwrap();
    for case in cases {
        let x = case["x"].as_u64().unwrap() as usize;
        let y = case["y"].as_u64().unwrap() as usize;
        let rows = case["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 15);
        for (row, expected) in rows.iter().enumerate() {
            let start = (y + row) * bitmap.stride() + x * 4;
            let actual: String = bitmap.pixels()[start..start + 15 * 4]
                .chunks_exact(4)
                .map(|p| format!("{:02x}{:02x}{:02x}", p[0], p[1], p[2]))
                .collect();
            assert_eq!(actual, expected.as_str().unwrap(), "x={x}, row={row}");
        }
    }
}

#[test]
fn search_clear_button_tracks_hover_before_focus() {
    for (state, expected) in fixture()["search"].as_object().unwrap() {
        let mut app =
            TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
        let doc = app.document().clone();
        let field = child(
            &doc,
            &doc.body(),
            "input",
            "position:absolute;left:10px;top:10px;width:100px;height:20px;font:13px Arial;outline:none",
        );
        field.set_attribute("type", "search").unwrap();
        if state != "empty" {
            field.set_attribute("value", "Text").unwrap();
        }
        if matches!(state.as_str(), "disabled" | "readonly") {
            field.set_attribute(state, "").unwrap();
        }
        app.advance_frame(16.0);
        let seen = [200., 30., 200.].map(|x| {
            app.pointer_move(Point::new(x, 20.), Modifiers::NONE);
            app.advance_frame(16.0);
            assert!(doc.focused_element().unwrap().is_none());
            let bitmap = doc.render_to_bitmap().unwrap();
            (14..26).any(|row| {
                (91..106).any(|col| bitmap.pixels()[row * bitmap.stride() + col * 4] < 128)
            })
        });
        assert_eq!(serde_json::json!(seen), *expected, "{state}");
        let at = Point::new(100., 20.);
        app.pointer_move(at, Modifiers::NONE);
        app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
        app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
        if state == "enabled" {
            assert!(field
                .is_same_node(&doc.focused_element().unwrap().unwrap())
                .unwrap());
        }
        let value = if matches!(state.as_str(), "disabled" | "readonly") {
            "Text"
        } else {
            ""
        };
        assert_eq!(
            field.control_value().unwrap().as_deref(),
            Some(value),
            "{state}"
        );
    }
}

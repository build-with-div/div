//! The boxes of the C examples against pinned Chromium 147 at real scale
//! factors. `tools/qualification/capture_c_example_geometry_oracle.py` plays
//! the recorded cases in Chromium; this test plays them in Div and compares
//! every read. The C programs that `tools/ffi/verify_abi.py` runs expect the
//! same values.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{ScrollAlignment, ScrollButtonDirection, ScrollIntoViewOptions};
use serde_json::{Map, Value};

#[cfg(windows)]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/c-example-geometry-v1/chromium-windows.json");
#[cfg(not(windows))]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/c-example-geometry-v1/chromium-linux.json");

fn write_style(element: &Element, style: &Map<String, Value>) {
    let text: Vec<_> = style
        .iter()
        .map(|(name, value)| format!("{name}:{}", value.as_str().unwrap()))
        .collect();
    element.set_attribute("style", &text.join(";")).unwrap();
}

fn read(element: &Element) -> [f64; 10] {
    let rect = element.bounding_rect().unwrap().unwrap();
    [
        rect.x.into(),
        rect.y.into(),
        rect.width.into(),
        rect.height.into(),
        element.client_width().unwrap().into(),
        element.client_height().unwrap().into(),
        element.scroll_width().unwrap().into(),
        element.scroll_height().unwrap().into(),
        element.scroll_left().unwrap(),
        element.scroll_top().unwrap(),
    ]
}

fn play(case: &Value, image: &str, scale: f64) -> Vec<Vec<[f64; 10]>> {
    let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    let document = app.document().clone();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let (mut styles, mut boxes) = (Vec::new(), Vec::<Element>::new());
    for spec in case["boxes"].as_array().unwrap() {
        let tag = spec[1].as_str().unwrap();
        let element = Element::create(&document, tag).unwrap();
        let style = spec[2].as_object().unwrap().clone();
        write_style(&element, &style);
        let parent = spec[0].as_u64().map(|parent| &boxes[parent as usize]);
        parent.unwrap_or(&body).append_child(&element).unwrap();
        if tag == "img" {
            element.set_attribute("src", image).unwrap();
            while !element.complete().unwrap() {
                app.run_ready_tasks().unwrap();
                std::thread::yield_now();
            }
        }
        styles.push(style);
        boxes.push(element);
    }
    let button = case["button"].as_str().map(|direction| {
        let direction = match direction {
            "down" => ScrollButtonDirection::Down,
            "right" => ScrollButtonDirection::Right,
            other => panic!("no direction {other}"),
        };
        boxes[0].create_scroll_button(direction).unwrap()
    });
    let all = |boxes: &[Element]| boxes.iter().map(read).collect();
    let mut reads = vec![all(&boxes)];
    for step in case["steps"].as_array().unwrap() {
        let index = step[1].as_u64().unwrap() as usize;
        match step[0].as_str().unwrap() {
            "set" => {
                for (name, value) in step[2].as_object().unwrap() {
                    if value == "" {
                        styles[index].remove(name);
                    } else {
                        styles[index].insert(name.clone(), value.clone());
                    }
                }
                write_style(&boxes[index], &styles[index]);
            }
            "scroll" => boxes[index]
                .scroll_to(step[2].as_f64().unwrap(), step[3].as_f64().unwrap())
                .unwrap(),
            "reveal" => boxes[index]
                .scroll_into_view(ScrollIntoViewOptions {
                    block: ScrollAlignment::Nearest,
                    inline: ScrollAlignment::Nearest,
                    ..Default::default()
                })
                .unwrap(),
            "press" => button.as_ref().unwrap().activate().unwrap(),
            other => panic!("no step {other}"),
        }
        reads.push(all(&boxes));
    }
    reads
}

#[test]
fn the_c_examples_have_chromiums_boxes() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let names = oracle["reads"].as_array().unwrap();
    let image = oracle["image"].as_str().unwrap();
    let (mut wrong, mut compared) = (Vec::new(), 0);
    for (name, recorded) in oracle["cases"].as_object().unwrap() {
        for (scale, chromium) in recorded.as_object().unwrap() {
            let Ok(factor) = scale.parse::<f64>() else {
                continue;
            };
            let div = play(&recorded["case"], image, factor);
            assert_eq!(div.len(), chromium.as_array().unwrap().len());
            for (step, boxes) in div.iter().enumerate() {
                for (index, values) in boxes.iter().enumerate() {
                    for (value, found) in values.iter().enumerate() {
                        let expected = chromium[step][index][value].as_f64().unwrap();
                        compared += 1;
                        // Chromium's scroll offsets and rectangles are floats.
                        if *found as f32 != expected as f32 {
                            wrong.push(format!(
                                "{name} {scale}x, after step {step}, box {index}: {} {found}, Chromium {expected}",
                                names[value].as_str().unwrap()
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {compared} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

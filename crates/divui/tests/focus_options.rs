//! `focus()` with `focusVisible` and `preventScroll` against pinned Chromium
//! 147 (`tests/fidelity/fixtures/focus-options-v1`, written by
//! `tools/qualification/capture_focus_options_oracle.py`).

use div::prelude::*;
use div::{PointerInput, PointerInputKind};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/focus-options-v1/chromium-linux.json");

div::stylesheet!(states {
    :focus-visible { flex-shrink: 7 }
});

fn page() -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
    )
    .unwrap();
    document.adopt_stylesheet(&states::SHEET).unwrap();
    let node = |id: &str, parent: &Element, style: &Style| {
        let node = Element::create(&document, "div").unwrap();
        node.set_attribute("id", id).unwrap();
        node.apply_style(style).unwrap();
        parent.append_child(&node).unwrap();
        node
    };
    let body = document.body();
    let scroller = node(
        "scroller",
        &body,
        &style! { position: absolute; left: 0; top: 0; width: 200px; height: 100px; overflow: auto },
    );
    let tall = node(
        "tall",
        &scroller,
        &style! { position: relative; height: 1000px },
    );
    let targets = [
        node(
            "near",
            &tall,
            &style! { position: absolute; left: 10px; top: 90px; width: 50px; height: 20px },
        ),
        node(
            "low",
            &tall,
            &style! { position: absolute; left: 10px; top: 500px; width: 50px; height: 20px },
        ),
        node(
            "button",
            &body,
            &style! { position: absolute; left: 220px; top: 0; width: 80px; height: 30px },
        ),
        node(
            "other",
            &body,
            &style! { position: absolute; left: 220px; top: 80px; width: 80px; height: 30px },
        ),
    ];
    for target in targets {
        target.set_attribute("tabindex", "0").unwrap();
    }
    document
}

fn options(value: &Value) -> FocusOptions {
    FocusOptions {
        prevent_scroll: value["preventScroll"].as_bool().unwrap_or(false),
        focus_visible: value["focusVisible"].as_bool(),
    }
}

#[test]
fn focus_options_equal_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let scenarios = oracle["scenarios"].as_object().unwrap();
    let mut wrong = Vec::new();
    for (name, scenario) in scenarios {
        let document = page();
        let by_id = |id: &str| document.element_by_id(id).unwrap().unwrap();
        let steps = scenario["steps"].as_array().unwrap();
        let focus = steps.iter().find(|step| step[2].is_string()).unwrap();
        let target = by_id(focus[1].as_str().unwrap());
        for (step, expected) in steps.iter().zip(scenario["states"].as_array().unwrap()) {
            let chosen = options(&oracle["options"][step[2].as_str().unwrap_or("none")]);
            let mouse = |kind| {
                let (x, y) = (
                    step[1].as_f64().unwrap() as f32,
                    step[2].as_f64().unwrap() as f32,
                );
                document
                    .dispatch_pointer_input(PointerInput::mouse(kind, x, y))
                    .unwrap();
            };
            match step[0].as_str().unwrap() {
                "focus" => target.focus_with(chosen).unwrap(),
                kind @ ("on-pointerdown" | "on-pointerdown-prevented") => {
                    let prevent = kind.ends_with("prevented");
                    target
                        .on("pointerdown", move |event| {
                            if prevent {
                                event.prevent_default();
                            }
                            event.current_target().unwrap().focus_with(chosen).unwrap();
                        })
                        .unwrap();
                }
                "click" => {
                    mouse(PointerInputKind::Down);
                    mouse(PointerInputKind::Up);
                }
                "up" => mouse(PointerInputKind::Up),
                "watch" => {}
                "down" if step[1].is_number() => mouse(PointerInputKind::Down),
                key @ ("key" | "control" | "letter" | "down") => {
                    let (code, modifiers) = match key {
                        "key" => (16, Modifiers::SHIFT),
                        "control" => (17, Modifiers::CTRL),
                        "letter" => (65, Modifiers::NONE),
                        _ => (40, Modifiers::NONE),
                    };
                    for event in [KeyEventType::Down, KeyEventType::Up] {
                        document
                            .dispatch_key_event(event, code, None, modifiers)
                            .unwrap();
                    }
                }
                other => panic!("{other}"),
            }
            document.begin_frame(0.0).unwrap();
            let state = json!([
                target.has_focus().unwrap(),
                target.computed_style().unwrap().flex_shrink == 7.0,
                by_id("scroller").scroll_top().unwrap(),
            ]);
            let expected = json!([expected[0], expected[1], expected[2].as_f64()]);
            if state != expected {
                wrong.push(format!("{name} {step}: {state}, Chromium {expected}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(scenarios.len(), 58);
}

//! `movementX` and `movementY` of every mouse and pointer event against
//! pinned Chromium 147 (`tests/fidelity/fixtures/pointer-movement-v1`,
//! written by `tools/qualification/capture_pointer_movement_oracle.py`).

use div::prelude::*;
use div::EventPhase;
use div::{PointerId, PointerInput, PointerInputKind, PointerType};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/pointer-movement-v1/chromium-linux.json");

const TYPES: [&str; 19] = [
    "pointerover",
    "pointerenter",
    "pointerdown",
    "pointermove",
    "pointerup",
    "pointerout",
    "pointerleave",
    "pointercancel",
    "mouseover",
    "mouseenter",
    "mousedown",
    "mousemove",
    "mouseup",
    "mouseout",
    "mouseleave",
    "click",
    "dblclick",
    "auxclick",
    "contextmenu",
];

type Log = Rc<RefCell<Vec<Value>>>;

fn page() -> (Document, Log) {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
    )
    .unwrap();
    let log = Log::default();
    for (id, left) in [("a", 20.0), ("b", 120.0)] {
        let node = Element::create(&document, "div").unwrap();
        node.apply_style(&style! { position: absolute; top: 20px; width: 100px; height: 100px })
            .unwrap();
        node.set_property(StyleProperty::Left, LengthValue::px(left).into())
            .unwrap();
        document.body().append_child(&node).unwrap();
        for name in TYPES {
            let log = log.clone();
            node.on(name, move |event: &Event| {
                if event.phase() != Some(EventPhase::Target) {
                    return;
                }
                let info = event.mouse_info().expect("a mouse or pointer event");
                log.borrow_mut().push(json!([
                    event.event_type,
                    id,
                    info.movement.x,
                    info.movement.y
                ]));
            })
            .unwrap();
        }
    }
    (document, log)
}

/// One input of the capture. A touch's id is 2, any id but the mouse's.
fn input(step: &[Value]) -> PointerInput {
    let number = |value: &Value| value.as_f64().unwrap() as f32;
    let touch = step[0] == "touch";
    let (kind, x, y) = if touch {
        (&step[1], &step[2], &step[3])
    } else {
        (&step[0], &step[1], &step[2])
    };
    PointerInput {
        kind: match kind.as_str().unwrap() {
            "move" | "touchMove" => PointerInputKind::Move,
            "down" | "touchStart" => PointerInputKind::Down,
            _ => PointerInputKind::Up,
        },
        pointer_type: if touch {
            PointerType::Touch
        } else {
            PointerType::Mouse
        },
        pointer_id: if touch {
            PointerId(2)
        } else {
            PointerId::MOUSE
        },
        ..PointerInput::mouse(PointerInputKind::Move, number(x), number(y))
    }
}

#[test]
fn movement_equals_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut events = 0;
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let (document, log) = page();
        let steps = scenario["steps"].as_array().unwrap();
        for (step, expected) in steps.iter().zip(scenario["events"].as_array().unwrap()) {
            document
                .dispatch_pointer_input(input(step.as_array().unwrap()))
                .unwrap();
            document.begin_frame(0.0).unwrap();
            // The page's client points are the pointer-events oracle's.
            let expected: Vec<Value> = expected
                .as_array()
                .unwrap()
                .iter()
                .map(|e| json!([e[0], e[1], e[4].as_f64(), e[5].as_f64()]))
                .collect();
            let actual = log.borrow_mut().split_off(0);
            if name == "touch" && step[1] == "touchMove" {
                // Chromium starts panning here and cancels the pointer; Div's
                // touch panning belongs to the embedder. Compare the moves.
                let moves = |list: &[Value]| -> Vec<Value> {
                    let moves = list.iter().filter(|e| e[0] == "pointermove");
                    moves.cloned().collect()
                };
                if !expected.is_empty() {
                    assert_eq!(moves(&actual), moves(&expected), "{name} {step}");
                }
                continue;
            }
            if name == "touch" && step[1] == "touchEnd" {
                continue;
            }
            events += expected.len();
            assert_eq!(actual, expected, "{name} {step}");
        }
    }
    assert!(events > 60, "{events} events compared");
}

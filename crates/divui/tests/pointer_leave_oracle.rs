//! What happens when the mouse leaves the window, against pinned Chromium 147.
//!
//! `tools/qualification/capture_pointer_leave_oracle.py` recorded the events of
//! a page with two nested boxes, and which elements match `:hover` and
//! `:active` and hold the pointer's capture after every input, in
//! `tests/fidelity/fixtures/pointer-leave-v1/chromium-windows.json`. This test
//! replays the inputs and requires the same events in the same order and the
//! same states. The recorded `relatedTarget` is not compared: Div's mouse and
//! pointer events don't have it.

use div::prelude::*;
use div::{EventPhase, PointerId, PointerInput, PointerInputKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/pointer-leave-v1/chromium-windows.json");

const EVENTS: [&str; 18] = [
    "pointerover",
    "pointerenter",
    "pointerdown",
    "pointermove",
    "pointerup",
    "pointercancel",
    "pointerout",
    "pointerleave",
    "gotpointercapture",
    "lostpointercapture",
    "mouseover",
    "mouseenter",
    "mousedown",
    "mousemove",
    "mouseup",
    "mouseout",
    "mouseleave",
    "click",
];

/// Named gap: with a button held, Chromium's page keeps getting the mouse
/// outside the window, and `<html>` is its target there unless a box has the
/// capture. It stays the target after a release outside, until the mouse
/// leaves. Div has no target there: nothing is entered, and the release
/// reaches no element. These are the steps (scenario, index) whose events and
/// `:hover` differ for that reason; `:active` and the capture are equal.
const NO_TARGET_OUTSIDE: [(&str, usize); 7] = [
    ("captured-released-outside", 4),
    ("captured-released-outside", 5),
    ("pressed-released-inside", 2),
    ("pressed-released-inside", 3),
    ("pressed-released-outside", 2),
    ("pressed-released-outside", 3),
    ("pressed-released-outside", 4),
];

type Log = Rc<RefCell<Vec<Value>>>;

/// The capture's page. Every element and the document log the events they
/// get as the target.
fn page(capture: bool) -> (Document, Vec<(&'static str, Element)>, Log) {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
    )
    .unwrap();
    let html = document.document_element();
    let body = document.body();
    let outer = Element::create(&document, "div").unwrap();
    let inner = Element::create(&document, "div").unwrap();
    for (element, style) in [
        (&html, "margin: 0"),
        (&body, "margin: 0; height: 250px"),
        (
            &outer,
            "position: absolute; left: 20px; top: 20px; width: 160px; height: 160px",
        ),
        (
            &inner,
            "position: absolute; left: 20px; top: 20px; width: 100px; height: 100px",
        ),
    ] {
        element.set_attribute("style", style).unwrap();
    }
    body.append_child(&outer).unwrap();
    outer.append_child(&inner).unwrap();
    let elements = vec![
        ("html", html),
        ("body", body),
        ("outer", outer),
        ("inner", inner),
    ];
    let log = Log::default();
    let record = |log: &Log, target: &str, event: &Event| {
        if event.phase() != Some(EventPhase::Target) {
            return;
        }
        let mouse = event.mouse_info().expect("a mouse or pointer event");
        log.borrow_mut().push(json!([
            event.event_type,
            target,
            mouse.buttons.bits(),
            mouse.client.x,
            mouse.client.y
        ]));
    };
    for event_type in EVENTS {
        for (name, element) in &elements {
            let (log, name, captor) = (log.clone(), *name, element.clone());
            element
                .on(event_type, move |event| {
                    record(&log, name, event);
                    if capture
                        && event_type == "pointerdown"
                        && event.phase() == Some(EventPhase::Target)
                    {
                        captor.set_pointer_capture(PointerId::MOUSE).unwrap();
                    }
                })
                .unwrap();
        }
        let log = log.clone();
        document
            .on(event_type, move |event| record(&log, "document", event))
            .unwrap();
    }
    document.update_all().unwrap();
    (document, elements, log)
}

/// A recorded event without its `relatedTarget`, which `MouseInfo` doesn't have.
fn recorded(value: &Value) -> Value {
    let event = value.as_array().unwrap();
    json!([
        event[0],
        event[1],
        event[3],
        event[4].as_f64().unwrap() as f32,
        event[5].as_f64().unwrap() as f32
    ])
}

#[test]
fn a_leaving_mouse_does_what_it_does_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut failures = Vec::new();
    let (mut events, mut leaves) = (0, 0);
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let (document, elements, log) = page(scenario["capture"].as_bool().unwrap());
        for (index, step) in scenario["steps"].as_array().unwrap().iter().enumerate() {
            let input = &step["input"];
            let kind = match input[0].as_str().unwrap() {
                "move" => PointerInputKind::Move,
                "leave" => PointerInputKind::Leave,
                "down" => PointerInputKind::Down,
                "up" => PointerInputKind::Up,
                other => panic!("unknown input {other}"),
            };
            leaves += usize::from(kind == PointerInputKind::Leave);
            let at = |index: usize| input[index].as_f64().unwrap() as f32;
            document
                .dispatch_pointer_input(PointerInput::mouse(kind, at(1), at(2)))
                .unwrap();
            document.update_all().unwrap();
            let matching = |test: &dyn Fn(&Element) -> bool| -> Vec<&str> {
                let matching = elements.iter().filter(|(_, element)| test(element));
                matching.map(|(name, _)| *name).collect()
            };
            let expected: Vec<Value> = step["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(recorded)
                .collect();
            events += expected.len();
            let actual = log.borrow_mut().split_off(0);
            let hovered = json!(matching(&|e| e.is_hovered().unwrap()));
            let same = json!(expected) == json!(actual) && step["hover"] == hovered;
            let gap = NO_TARGET_OUTSIDE.contains(&(name.as_str(), index));
            if gap && same {
                failures.push(format!("{name} step {index} {input}: no gap any more"));
            } else if !gap && !same {
                failures.push(format!(
                    "{name} step {index} {input}:\n  Chromium {} {}\n  Div      {} {hovered}",
                    json!(expected),
                    step["hover"],
                    json!(actual)
                ));
            }
            for (what, expected, actual) in [
                (
                    ":active",
                    step["active"].clone(),
                    json!(matching(&|e| e.is_active().unwrap())),
                ),
                (
                    "captured",
                    step["captured"].clone(),
                    json!(matching(&|e| e
                        .has_pointer_capture(PointerId::MOUSE)
                        .unwrap())),
                ),
            ] {
                if expected != actual {
                    failures.push(format!(
                        "{name} step {index} {input} {what}:\n  Chromium {expected}\n  Div      {actual}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!((events, leaves), (430, 14));
}

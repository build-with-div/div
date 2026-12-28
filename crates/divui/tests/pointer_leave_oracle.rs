//! What the mouse, a pen and a finger do outside the window, against pinned
//! Chromium 147.
//!
//! `tools/qualification/capture_pointer_leave_oracle.py` recorded the events of
//! a page with two nested boxes, and which elements match `:hover` and
//! `:active` and hold the pointer's capture after every input, in
//! `tests/fidelity/fixtures/pointer-leave-v1/chromium-windows.json`. This test
//! replays the inputs and requires the same events in the same order and the
//! same states. The recorded `relatedTarget` is not compared: Div's mouse and
//! pointer events don't have it.
//!
//! Windows reports a leave at the first move outside, also during a drag. So
//! the test sends one before each such move, which must change nothing.

use div::prelude::*;
use div::{EventPhase, PointerId, PointerInput, PointerInputKind, PointerType};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/pointer-leave-v1/chromium-windows.json");

const EVENTS: [&str; 22] = [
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
    "auxclick",
    "contextmenu",
    "input",
    "change",
];

/// Named gaps: what differs from Chromium at a step.
fn gap(scenario: &str, step: usize, what: &str) -> bool {
    match (scenario, what) {
        // The element that a secondary button's release opens a context menu
        // on matches `:active` until the next input, inside the page as well.
        ("pressed-secondary" | "pressed-secondary-first-up", ":active") => step == 4,
        (
            "pressed-two-buttons" | "captured-two-buttons" | "pressed-again-other-held",
            ":active",
        ) => step == 6,
        ("range-two-buttons", ":active") => step == 7,
        // With a capture that lasts, the element under the mouse then matches
        // `:hover` too, and not the captor.
        ("captured-secondary-first-up", ":active" | ":hover") => step == 4,
        // A captor without a box doesn't match `:hover`.
        ("captured-then-hidden", ":hover") => (3..6).contains(&step),
        // `:hover` ignores the capture of a pen.
        ("pen-captured", ":hover") => step == 2 || step == 4,
        // A control that is disabled while it is pressed stops matching
        // `:active`, and gets no `mouseup`.
        ("captured-then-disabled", ":active") => step == 3 || step == 4,
        ("captured-then-disabled", "events") => step == 5,
        ("captured-then-disabled", "all events") => true,
        ("range-disabled", "events") => step == 6,
        ("range-disabled", "all events") => true,
        // A range that is removed while its thumb is held sends a `change`.
        ("range-removed", "events") => step == 3,
        ("range-removed", "all events") => true,
        // A list box tells its choice after the click of a release outside,
        // and after the boundary events of the move that shows a missed one.
        ("list-released-outside", "events") => step == 4,
        ("list-release-missed", "events") => step == 4,
        ("list-released-outside" | "list-release-missed", "all events") => true,
        // A captor that is removed while the mouse is outside the window
        // takes `:active` from its ancestors too, except from `<html>`.
        ("captured-then-removed" | "range-removed", ":active") => step == 3 || step == 4,
        // After a range's thumb is released outside, Chromium sends the leave
        // by itself; in Div the same events come with the window's leave.
        ("pressed-range", "events") => step == 6 || step == 7,
        ("pressed-range", ":hover") => step == 6,
        // A finger's element doesn't match `:active` while it is held.
        ("touch" | "touch-range", ":active") => step < 3,
        ("touch-without-capture", ":active") => step < 4,
        ("touch-cancelled", ":active") => step < 2,
        // A range that a finger held sends its `change` last.
        ("touch-range", "events") => step == 3,
        ("touch-range", "all events") => true,
        _ => false,
    }
}

type Log = Rc<RefCell<Vec<Value>>>;
type Elements = Vec<(&'static str, Element)>;

/// The capture's page. Every element and the document log the events they
/// get as the target.
fn page(scenario: &Value, id: &Rc<Cell<PointerId>>) -> (Document, Elements, Log) {
    let (capture, markup, sheet) = (
        scenario["capture"].clone(),
        scenario["inner"].as_str().unwrap(),
        scenario["style"].as_str().unwrap(),
    );
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
    )
    .unwrap();
    let html = document.document_element();
    let body = document.body();
    let outer = Element::create(&document, "div").unwrap();
    let inner = match markup {
        r#"<div id="inner"></div>"# => Element::create(&document, "div").unwrap(),
        r#"<button id="inner"></button>"# => Element::create(&document, "button").unwrap(),
        r#"<input id="inner" type="range">"# => {
            let range = Element::create(&document, "input").unwrap();
            range.set_attribute("type", "range").unwrap();
            range
        }
        r#"<input id="inner" value="some words in a field">"# => {
            let field = Element::create(&document, "input").unwrap();
            field
                .set_attribute("value", "some words in a field")
                .unwrap();
            field
        }
        list if list.starts_with("<select") => {
            let select = Element::create(&document, "select").unwrap();
            select.set_attribute("size", "4").unwrap();
            for name in ["a", "b", "c", "d", "e", "f"] {
                let option = Element::create(&document, "option").unwrap();
                option.set_text(name).unwrap();
                select.append_child(&option).unwrap();
            }
            select
        }
        other => panic!("unknown element {other}"),
    };
    let (html_style, outer_width) = match sheet {
        "" => ("margin: 0", 160),
        "html { touch-action: none }" => ("margin: 0; touch-action: none", 160),
        "#outer { width: 900px }" => ("margin: 0", 900),
        other => panic!("unknown style {other}"),
    };
    let outer_style =
        format!("position: absolute; left: 20px; top: 20px; width: {outer_width}px; height: 160px");
    for (element, style) in [
        (&html, html_style),
        (&body, "margin: 0; height: 250px"),
        (&outer, &outer_style),
        (
            &inner,
            "position: absolute; left: 20px; top: 20px; width: 100px; height: 100px; \
             box-sizing: border-box; margin: 0; border: 0; padding: 0",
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
        let Some(mouse) = event.mouse_info() else {
            let nothing = Value::Null;
            log.borrow_mut()
                .push(json!([event.event_type, target, nothing, nothing, nothing]));
            return;
        };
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
            let (capture, id) = (capture.clone(), id.clone());
            element
                .on(event_type, move |event| {
                    record(&log, name, event);
                    if event_type == "pointerdown" && event.phase() == Some(EventPhase::Target) {
                        if capture == json!(true) {
                            captor.set_pointer_capture(id.get()).unwrap();
                        } else if capture == json!("release") {
                            captor.release_pointer_capture(id.get()).unwrap();
                        }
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
    let at = |index: usize| event[index].as_f64().map(|at| at as f32);
    json!([event[0], event[1], event[3], at(4), at(5)])
}

/// A step's input as Div gets it. A script's step has none.
fn input(kind: &str, scenario: &Value, id: PointerId, x: f32, y: f32) -> Option<PointerInput> {
    let (kind, button) = match kind {
        "move" => (PointerInputKind::Move, MouseButton::Main),
        "leave" => (PointerInputKind::Leave, MouseButton::Main),
        "down" => (PointerInputKind::Down, MouseButton::Main),
        "up" => (PointerInputKind::Up, MouseButton::Main),
        "down2" => (PointerInputKind::Down, MouseButton::Secondary),
        "up2" => (PointerInputKind::Up, MouseButton::Secondary),
        "missed" => (PointerInputKind::ReleaseMissed, MouseButton::Main),
        "cancel" => (PointerInputKind::Cancel, MouseButton::Main),
        "remove" | "disable" | "hide" | "capture" | "capture-outer" | "release"
        | "prevent-pointer" | "prevent-mouse" => return None,
        other => panic!("unknown input {other}"),
    };
    let mut input = PointerInput::mouse(kind, x, y).with_button(button);
    input.pointer_id = id;
    input.pointer_type = match scenario["pointer"].as_str().unwrap() {
        "mouse" => PointerType::Mouse,
        "pen" => PointerType::Pen,
        "touch" => PointerType::Touch,
        other => panic!("unknown pointer {other}"),
    };
    Some(input)
}

#[test]
fn a_pointer_outside_the_window_does_what_it_does_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let (width, height) = (400.0, 300.0);
    let mut failures = Vec::new();
    let (mut events, mut leaves, mut ignored) = (0, 0, 0);
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let id = Rc::new(Cell::new(match scenario["pointer"].as_str().unwrap() {
            "touch" => PointerId(2),
            _ => PointerId::MOUSE,
        }));
        let (document, elements, log) = page(scenario, &id);
        let inner = elements[3].1.clone();
        // Whether a button is held and none came up since.
        let mut pressed = false;
        let mut time = 0.0;
        // Of the whole scenario, whichever step the events came with.
        let (mut all_expected, mut all_actual) = (Vec::new(), Vec::new());
        for (index, step) in scenario["steps"].as_array().unwrap().iter().enumerate() {
            let recorded_input = &step["input"];
            let kind = recorded_input[0].as_str().unwrap();
            let at = |index: usize| recorded_input[index].as_f64().unwrap() as f32;
            let (x, y) = (at(1), at(2));
            let send = |kind: &str| {
                if let Some(input) = input(kind, scenario, id.get(), x, y) {
                    document.dispatch_pointer_input(input).unwrap();
                }
            };
            match kind {
                "remove" => inner.remove().unwrap(),
                "disable" => inner.set_attribute("disabled", "").unwrap(),
                "hide" => inner.set_attribute("style", "display: none").unwrap(),
                "capture" => inner.set_pointer_capture(id.get()).unwrap(),
                "capture-outer" => elements[2].1.set_pointer_capture(id.get()).unwrap(),
                "release" => inner.release_pointer_capture(id.get()).unwrap(),
                "prevent-pointer" | "prevent-mouse" => {
                    let pressed = match kind {
                        "prevent-pointer" => "pointerdown",
                        _ => "mousedown",
                    };
                    inner.on(pressed, |event| event.prevent_default()).unwrap();
                }
                "missed" => {
                    // The move that shows it, as desktop windows send it.
                    send("missed");
                    send("move");
                }
                _ => {
                    let outside = !(0.0..width).contains(&x) || !(0.0..height).contains(&y);
                    let captured = !step["captured"].as_array().unwrap().is_empty();
                    if kind == "move" && outside && (pressed || captured) {
                        ignored += 1;
                        send("leave");
                        assert_eq!(*log.borrow(), [Value::Null; 0], "{name} step {index}");
                    }
                    send(kind);
                }
            }
            leaves += usize::from(kind == "leave");
            pressed = match kind {
                "down" | "down2" => true,
                "up" | "up2" | "missed" => false,
                _ => pressed,
            };
            // Chromium drew frames after every input. In a frame both look
            // again at what is under a mouse that rests.
            time += 100.0;
            document.begin_frame(time).unwrap();
            let matching = |test: &dyn Fn(&Element) -> bool| -> Vec<&str> {
                let matching = elements.iter().filter(|(_, element)| {
                    // A removed element is in no document.
                    element.is_connected().unwrap_or(false) && test(element)
                });
                matching.map(|(name, _)| *name).collect()
            };
            let expected: Vec<Value> = step["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(recorded)
                .collect();
            // The capture is from Windows, where `contextmenu` follows the
            // secondary button's release. On Linux it follows the press
            // (click-count-v1).
            let here = |event: &Value| cfg!(windows) || event[0] != "contextmenu";
            events += expected.len();
            let expected: Vec<Value> = expected.into_iter().filter(here).collect();
            let mut actual = log.borrow_mut().split_off(0);
            actual.retain(here);
            all_expected.extend(expected.iter().cloned());
            all_actual.extend(actual.iter().cloned());
            for (what, expected, actual) in [
                ("events", json!(expected), json!(actual)),
                (
                    ":hover",
                    step["hover"].clone(),
                    json!(matching(&|e| e.is_hovered().unwrap())),
                ),
                (
                    ":active",
                    step["active"].clone(),
                    json!(matching(&|e| e.is_active().unwrap())),
                ),
                (
                    "captured",
                    step["captured"].clone(),
                    // A pointer that is gone has no capture.
                    json!(matching(&|e| e
                        .has_pointer_capture(id.get())
                        .unwrap_or(false))),
                ),
            ] {
                let gap = gap(name, index, what);
                if gap && expected == actual {
                    failures.push(format!("{name} step {index} {what}: no gap any more"));
                } else if !gap && expected != actual {
                    failures.push(format!(
                        "{name} step {index} {recorded_input} {what}:\n  Chromium {expected}\n  Div      {actual}"
                    ));
                }
            }
        }
        let gap = gap(name, 0, "all events");
        if gap == (all_expected == all_actual) {
            failures.push(format!(
                "{name}: all events in order: gap {gap}\n  Chromium {}\n  Div      {}",
                json!(all_expected),
                json!(all_actual)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!((events, leaves, ignored), (2312, 48, 63));
}

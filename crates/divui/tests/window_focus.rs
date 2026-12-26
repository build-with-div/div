//! A window that loses the focus and gets it back does to the page what
//! pinned Chromium does: the events in order, `document.hasFocus()`, the
//! focused element, what matches the focus and active pseudo-classes, and
//! the text field's value.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{Key, KeyEventType, ListenerOptions, Modifiers, PointerInput, PointerInputKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/app-services-v1/window-focus-linux.json");
/// A window that opens behind another one.
const BEHIND: &str =
    include_str!("../../../tests/fidelity/fixtures/app-services-v1/window-open-linux.json");

div::stylesheet!(states {
    body { margin: 0; }
    #field, #push {
        position: absolute; left: 10px; width: 100px; height: 20px;
        margin: 0; padding: 0; border-width: 0;
    }
    #field { top: 10px; }
    #push { top: 50px; }
    :focus { order: 7; }
    :focus-visible { flex-shrink: 7; }
    :focus-within { z-index: 7; }
    :active { flex-grow: 7; }
});

/// The events compared. The capture also has the pointer's boundary events,
/// which other oracles cover.
const EVENTS: [&str; 17] = [
    "focus",
    "blur",
    "focusin",
    "focusout",
    "change",
    "input",
    "compositionstart",
    "compositionupdate",
    "compositionend",
    "pointerdown",
    "mousedown",
    "pointerup",
    "mouseup",
    "click",
    "keydown",
    "keyup",
    "pointercancel",
];

type Log = Rc<RefCell<Vec<Value>>>;

fn name(element: &Element) -> Option<String> {
    element
        .get_attribute("id")
        .unwrap()
        .filter(|id| !id.is_empty())
}

/// The page of the capture tool, in a window that is active or not.
fn page(active: bool) -> (Document, Log) {
    let document = Document::new(500, 300).unwrap();
    document.set_window_focus(active).unwrap();
    document.adopt_stylesheet(&states::SHEET).unwrap();
    let html = document.document_element();
    html.set_id("html").unwrap();
    let body = document.body();
    body.set_id("body").unwrap();
    let parent = Element::create(&document, "div").unwrap();
    parent.set_id("box").unwrap();
    for (tag, id) in [("input", "field"), ("button", "push")] {
        let child = Element::create(&document, tag).unwrap();
        child.set_id(id).unwrap();
        if tag == "button" {
            child.set_text("x").unwrap();
        }
        parent.append_child(&child).unwrap();
    }
    body.append_child(&parent).unwrap();
    let log = Log::default();
    let capture = ListenerOptions {
        capture: true,
        ..Default::default()
    };
    for event_type in EVENTS {
        let log = log.clone();
        document
            .on_with(event_type, capture, move |event| {
                let target = event
                    .target()
                    .and_then(|target| name(&target))
                    .unwrap_or_else(|| "window".into());
                log.borrow_mut().push(json!([event_type, target]));
            })
            .unwrap();
    }
    document.begin_frame(0.0).unwrap();
    (document, log)
}

fn element(document: &Document, id: &str) -> Element {
    document.element_by_id(id).unwrap().unwrap()
}

fn step(document: &Document, step: &Value) {
    let word = |index: usize| step[index].as_str().unwrap();
    let mouse = |kind| {
        let point = |index: usize| step[index].as_f64().unwrap() as f32;
        document
            .dispatch_pointer_input(PointerInput::mouse(kind, point(2), point(3)))
            .unwrap();
    };
    // The capture tool's input gives a page's window the focus first, as the
    // window system does for a click.
    match word(0) {
        "mouse" | "key" | "type" | "compose" => document.set_window_focus(true).unwrap(),
        _ => {}
    }
    match (word(0), step.get(1).and_then(Value::as_str)) {
        ("window_blur", _) => document.set_window_focus(false).unwrap(),
        ("window_focus", _) => document.set_window_focus(true).unwrap(),
        ("focus", Some(id)) => element(document, id).focus().unwrap(),
        ("blur", Some(id)) => element(document, id).blur().unwrap(),
        ("type", Some(text)) => document.dispatch_text_input(text).unwrap(),
        ("compose", Some(text)) => {
            document.dispatch_composition_start().unwrap();
            document.dispatch_composition_update(text).unwrap();
        }
        ("mouse", Some("move")) => mouse(PointerInputKind::Move),
        ("mouse", Some("down")) => mouse(PointerInputKind::Down),
        ("mouse", Some("up")) => mouse(PointerInputKind::Up),
        ("key", Some(phase)) => {
            assert_eq!(word(2), " ");
            let phase = match phase {
                "keyDown" => KeyEventType::Down,
                _ => KeyEventType::Up,
            };
            document
                .dispatch_key(phase, Key::Space, Modifiers::NONE, false)
                .unwrap();
        }
        other => panic!("unknown step {other:?}"),
    }
    document.begin_frame(0.0).unwrap();
}

/// The same record as the capture tool's. A rule for each pseudo-class sets
/// one property, which shows what matches it.
fn state(document: &Document, log: &Log) -> Value {
    let matching = |shows: &dyn Fn(&ComputedStyle) -> bool| -> Vec<String> {
        ["html", "body", "box", "field", "push"]
            .into_iter()
            .filter(|id| shows(&element(document, id).computed_style().unwrap()))
            .map(str::to_owned)
            .collect()
    };
    json!({
        "events": log.borrow_mut().drain(..).collect::<Vec<_>>(),
        "hasFocus": document.has_focus(),
        "activeElement": document
            .focused_element()
            .unwrap()
            .and_then(|element| name(&element))
            .unwrap_or_else(|| "body".into()),
        "focus": matching(&|style| style.order == 7),
        "focusVisible": matching(&|style| style.flex_shrink == 7.0),
        "focusWithin": matching(&|style| style.z_index == Some(7)),
        "active": matching(&|style| style.flex_grow == 7.0),
        "value": element(document, "field").control_value().unwrap().unwrap_or_default(),
    })
}

#[test]
fn a_page_sees_its_window_lose_and_get_the_focus_as_in_chromium() {
    // Known difference: an element that gets the focus while the window is
    // away matches `:focus-within` in Chromium, though it does not match
    // `:focus`.
    let differences = [("moved_while_away/3/focusWithin", json!(["push"]), json!([]))];
    assert_eq!(compare(ORACLE, true, &differences), 360);
}

#[test]
fn a_window_that_opens_behind_others_moves_the_focus_without_events_as_in_chromium() {
    let within = |id: &str| json!(["html", "body", "box", id]);
    let twice = json!([["focus", "window"], ["focus", "window"]]);
    let differences = [
        // `:focus-within`, as above.
        ("field_focused/1/focusWithin", within("field"), json!([])),
        ("focus_moved/1/focusWithin", within("field"), json!([])),
        ("focus_moved/2/focusWithin", within("field"), json!([])),
        ("focus_moved/3/focusWithin", within("push"), json!([])),
        ("focus_moved/6/focusWithin", within("field"), json!([])),
        // Known difference: with nothing focused, the first activation of a
        // window fires its `focus` twice in Chromium.
        (
            "nothing_focused/1/events",
            twice,
            json!([["focus", "window"]]),
        ),
    ];
    assert_eq!(compare(BEHIND, false, &differences), 112);
}

/// Play every scenario of a capture and compare each part of each record,
/// apart from the named differences: where, Chromium's value and Div's.
fn compare(oracle: &str, active: bool, differences: &[(&str, Value, Value)]) -> usize {
    let oracle: Value = serde_json::from_str(oracle).unwrap();
    let mut report = String::new();
    let mut settled: Vec<&str> = differences.iter().map(|(place, ..)| *place).collect();
    let mut compared = 0;
    for (scenario, captured) in oracle["scenarios"].as_object().unwrap() {
        let (document, log) = page(active);
        let steps = captured["steps"].as_array().unwrap();
        let records = captured["records"].as_array().unwrap();
        assert_eq!(records.len(), steps.len() + 1);
        for (index, record) in records.iter().enumerate() {
            if index > 0 {
                step(&document, &steps[index - 1]);
            }
            let mut expected = record.clone();
            let events = expected["events"].as_array_mut().unwrap();
            events.retain(|event| EVENTS.contains(&event[0].as_str().unwrap()));
            for event in events.iter_mut() {
                event.as_array_mut().unwrap().truncate(2);
            }
            let actual = state(&document, &log);
            for (part, expected) in expected.as_object().unwrap() {
                compared += 1;
                let place = format!("{scenario}/{index}/{part}");
                if let Some((_, chromium, div)) =
                    differences.iter().find(|(known, ..)| *known == place)
                {
                    assert_eq!((expected, &actual[part]), (chromium, div), "{place}");
                    settled.retain(|known| *known != place);
                    continue;
                }
                if &actual[part] != expected {
                    report += &format!("{place}: {} but Chromium {expected}\n", actual[part]);
                }
            }
        }
    }
    assert!(report.is_empty(), "{report}");
    assert!(settled.is_empty(), "never compared: {settled:?}");
    compared
}

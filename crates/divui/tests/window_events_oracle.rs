//! What a document hears about its window, against pinned Chromium 147
//! (`tests/fidelity/fixtures/window-events-v1`,
//! `tools/qualification/capture_window_events_oracle.py`).

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::typed_style::parse_literal;
use div::VisibilityState;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<Value>>>;

fn oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/window-events-v1/chromium-linux.json"
    ))
    .unwrap()
}

fn metrics(width: &Value, height: &Value, scale: f64) -> ViewportMetrics {
    ViewportMetrics::from_logical_size(width.as_f64().unwrap(), height.as_f64().unwrap(), scale)
        .unwrap()
}

fn frames(document: &Document, count: usize) {
    for _ in 0..count {
        document
            .begin_frame(document.get_time().unwrap() + 16.0)
            .unwrap();
    }
}

/// The size a script reads, in whole CSS pixels.
fn size(document: &Document) -> (i64, i64) {
    let viewport = document.viewport().unwrap();
    (
        viewport.logical_width() as i64,
        viewport.logical_height() as i64,
    )
}

/// `resize` fires once a frame, with the size as it is then and before every
/// other event of the frame, also when the size went there and back.
#[test]
fn resize_fires_first_and_once_a_frame() {
    let oracle = oracle();
    for (name, steps) in oracle["resize_steps"].as_object().unwrap() {
        let document = Document::new(200, 100).unwrap();
        let body = document.body();
        body.set_property(
            StyleProperty::Height,
            parse_literal(StyleProperty::Height, "900px").unwrap(),
        )
        .unwrap();
        body.set_property(
            StyleProperty::Margin,
            parse_literal(StyleProperty::Margin, "0").unwrap(),
        )
        .unwrap();
        let log = Log::default();
        let push = |entry: fn(&Document, &Event) -> Value| {
            let (log, document) = (log.clone(), document.clone());
            move |event: &Event| log.borrow_mut().push(entry(&document, event))
        };
        document
            .on(
                "resize",
                push(|document, event| {
                    let (width, height) = size(document);
                    let target = event.phase() == Some(div::EventPhase::Target);
                    json!(["resize", width, height, target, 2])
                }),
            )
            .unwrap();
        document
            .on("scroll", push(|_, _| json!(["scroll"])))
            .unwrap();
        let query = document.match_media("(min-width: 250px)").unwrap();
        let queries = log.clone();
        let _query = query
            .on_change(move |event| {
                queries.borrow_mut().push(json!(["query", event.matches()]));
            })
            .unwrap();
        let observed = log.clone();
        let observer = ResizeObserver::new(&document, move |_, _| {
            observed.borrow_mut().push(json!(["observer"]));
        });
        observer.observe(&body, ResizeObserverBox::ContentBox);
        frames(&document, 2);
        log.borrow_mut().clear();

        for step in steps.as_array().unwrap() {
            document
                .set_viewport(metrics(&step[0], &step[1], 1.0))
                .unwrap();
            let scroll = step[2].as_f64().unwrap();
            if scroll > 0.0 {
                document.document_element().scroll_to(0.0, scroll).unwrap();
            }
            let (width, height) = size(&document);
            log.borrow_mut().push(json!(["read", width, height]));
        }
        let frame = log.clone();
        document.request_animation_frame(move |_| frame.borrow_mut().push(json!(["frame"])));
        frames(&document, 4);
        assert_eq!(
            Value::Array(log.borrow().clone()),
            oracle["resize"][name],
            "{name}"
        );
    }
}

/// The page's own events, with their properties: a new size fires `resize`,
/// a new scale alone or the same size does not.
#[test]
fn only_a_new_size_fires_resize() {
    let oracle = oracle();
    let document = Document::new(800, 600).unwrap();
    let log = Log::default();
    let (events, reader) = (log.clone(), document.clone());
    document
        .on("resize", move |event| {
            let (width, height) = size(&reader);
            events.borrow_mut().push(json!({
                "type": event.event_type, "interface": "Event", "target": "window",
                "bubbles": event.bubbles(), "cancelable": event.cancelable(),
                "size": [width, height], "scale": reader.device_pixel_ratio().unwrap() as i64,
            }));
        })
        .unwrap();
    // A size before the first frame is the size the page starts with.
    document
        .set_viewport(ViewportMetrics::from_logical_size(700.0, 500.0, 1.0).unwrap())
        .unwrap();
    frames(&document, 2);
    assert!(log.borrow().is_empty());
    for name in ["size", "scale_only", "size_and_scale", "same"] {
        let step = &oracle["viewport"][name];
        let set = &step["set"];
        document
            .set_viewport(metrics(&set[0], &set[1], set[2].as_f64().unwrap()))
            .unwrap();
        frames(&document, 2);
        let seen = std::mem::take(&mut *log.borrow_mut());
        assert_eq!(Value::Array(seen), step["events"], "{name}");
    }
}

#[test]
fn minimizing_the_window_hides_the_document() {
    let document = Document::new(800, 600).unwrap();
    let log = Log::default();
    let (events, reader) = (log.clone(), document.clone());
    document
        .on("visibilitychange", move |event| {
            let hidden = reader.visibility_state() == VisibilityState::Hidden;
            events.borrow_mut().push(json!({
                "type": event.event_type, "interface": "Event", "target": "document",
                "bubbles": event.bubbles(), "cancelable": event.cancelable(),
                "state": if hidden { "hidden" } else { "visible" }, "hidden": hidden,
            }));
        })
        .unwrap();
    for step in oracle()["visibility"].as_array().unwrap() {
        let state = match step["window"].as_str().unwrap() {
            "minimized" => VisibilityState::Hidden,
            _ => VisibilityState::Visible,
        };
        // Being told the same again is not a change.
        document.set_visibility_state(state).unwrap();
        document.set_visibility_state(state).unwrap();
        let seen = std::mem::take(&mut *log.borrow_mut());
        assert_eq!(Value::Array(seen), step["events"], "{step}");
    }
}

/// Ctrl+Insert copies, Shift+Insert pastes and Shift+Delete cuts. Div has no
/// `copy`, `cut` and `paste` events with any key (a named gap), so the test
/// compares the edits and their events.
#[test]
fn the_insert_and_delete_keys_reach_the_clipboard() {
    let oracle = oracle();
    let document = Document::new(400, 200).unwrap();
    let field = Element::create(&document, "input").unwrap();
    document.body().append_child(&field).unwrap();
    let log = Log::default();
    for event_type in ["beforeinput", "input"] {
        let (events, field) = (log.clone(), field.clone());
        document
            .on_capture(event_type, move |event| {
                let input = event.input_info().map(|info| info.input_type().as_str());
                events.borrow_mut().push(json!([
                    event.event_type,
                    input,
                    field.control_value().unwrap()
                ]));
            })
            .unwrap();
    }
    for (name, input) in oracle["edit_key_input"].as_object().unwrap() {
        field.set_control_value("one two").unwrap();
        field.focus().unwrap();
        let caret = input[3].as_u64().map(|caret| caret as usize);
        field
            .set_selection_range(
                caret.unwrap_or(0),
                caret.unwrap_or(3),
                SelectionDirection::None,
            )
            .unwrap();
        frames(&document, 1);
        log.borrow_mut().clear();
        let key = match input[0].as_str().unwrap() {
            "Insert" => Key::Insert,
            "Delete" => Key::Delete,
            other => panic!("{other}"),
        };
        // DevTools' modifier bits: Alt 1, Ctrl 2, Meta 4, Shift 8.
        let bits = input[2].as_u64().unwrap();
        let mut modifiers = Modifiers::NONE;
        for (bit, modifier) in [
            (1, Modifiers::ALT),
            (2, Modifiers::CTRL),
            (8, Modifiers::SHIFT),
        ] {
            if bits & bit != 0 {
                modifiers |= modifier;
            }
        }
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            document.dispatch_key(kind, key, modifiers, false).unwrap();
        }
        let expected = &oracle["edit_keys"][name];
        let seen = std::mem::take(&mut *log.borrow_mut());
        let edits: Vec<_> = expected["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| !event[1].is_null())
            .cloned()
            .collect();
        assert_eq!(seen, edits, "{name}");
        assert_eq!(
            field.control_value().unwrap().as_deref(),
            expected["value"].as_str(),
            "{name}"
        );
    }
}

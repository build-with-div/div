//! `inert`, a `details` without a `summary`, a search field's clear button
//! and a held number arrow, against pinned Windows Chromium 147:
//! `tests/fidelity/fixtures/form-extras-v1/chromium-windows.json`, which
//! `tools/qualification/capture_form_extras_oracle.py` records.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{
    Element, FindOptions, Key, LogicalSize, Modifiers, MouseButton, Point, PointerInput,
    PointerInputKind, StylePreset,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/form-extras-v1/chromium-windows.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

type Log = Rc<RefCell<Vec<Value>>>;

const LOGGED: [&str; 11] = [
    "pointerdown",
    "mousedown",
    "mouseup",
    "click",
    "dblclick",
    "focus",
    "blur",
    "input",
    "change",
    "search",
    "toggle",
];

fn name_of(element: Option<Element>) -> Value {
    match element {
        None => Value::Null,
        Some(element) => match element.get_attribute("id").unwrap() {
            Some(id) => json!(id),
            None => json!(element
                .local_name()
                .unwrap()
                .unwrap_or_default()
                .to_uppercase()),
        },
    }
}

/// A page like the capture's, from `(tag, attributes, text, parent)` rows:
/// `parent` is the index of an earlier row, or `None` for the body.
fn page(rows: &[(&str, &[(&str, &str)], &str, Option<usize>)]) -> (TestApp, Vec<Element>, Log) {
    let mut app = TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
    let document = app.document().clone();
    document
        .body()
        .set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
        .unwrap();
    let mut elements: Vec<Element> = Vec::new();
    for (tag, attributes, text, parent) in rows {
        let element = Element::create(&document, tag).unwrap();
        for (name, value) in *attributes {
            element.set_attribute(name, value).unwrap();
        }
        if !text.is_empty() {
            element.set_text(text).unwrap();
        }
        match parent {
            Some(index) => elements[*index].append_child(&element).unwrap(),
            None => document.body().append_child(&element).unwrap(),
        }
        elements.push(element);
    }
    let log: Log = Rc::default();
    for kind in LOGGED {
        let log = log.clone();
        document
            .on_capture(kind, move |event| {
                log.borrow_mut()
                    .push(json!([kind, name_of(event.target())]))
            })
            .unwrap();
    }
    app.advance_frame(16.0);
    app.advance_frame(16.0);
    log.borrow_mut().clear();
    (app, elements, log)
}

fn take(log: &Log) -> Value {
    json!(std::mem::take(&mut *log.borrow_mut()))
}

fn focused(app: &TestApp) -> Value {
    let element = app.document().focused_element().unwrap();
    element.map_or(json!("BODY"), |element| name_of(Some(element)))
}

fn click_at(app: &mut TestApp, x: f32, y: f32) {
    app.pointer(PointerInput::mouse(PointerInputKind::Move, x, y));
    // The CDP capture supplies clickCount=1 on both inputs. Match it rather
    // than letting the host infer a click series from wall-clock timing.
    for kind in [PointerInputKind::Down, PointerInputKind::Up] {
        app.pointer(PointerInput::mouse(kind, x, y).with_click_count(1));
    }
    app.advance_frame(16.0);
}

/// The capture logs the window's own focus as `["focus", null]`; Div's
/// headless window has it already.
fn without_window_focus(events: &Value) -> Value {
    json!(events
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| json!([entry[0], entry[1]]))
        .filter(|entry| entry != &json!(["focus", null]))
        .collect::<Vec<_>>())
}

fn inert_page() -> (TestApp, Vec<Element>, Log) {
    page(&[
        ("button", &[("id", "before")], "before", None),
        ("div", &[("id", "zone"), ("inert", "")], "", None),
        ("button", &[("id", "inner")], "inner", Some(1)),
        (
            "input",
            &[("id", "field"), ("value", "field text")],
            "",
            Some(1),
        ),
        ("p", &[("id", "para")], "Inert words here", Some(1)),
        ("button", &[("id", "after")], "after", None),
        ("p", &[("id", "live")], "Live words here", None),
    ])
}

#[test]
fn inert_content_takes_no_focus_pointer_selection_or_find() {
    let chrome = &oracle()["results"]["inert"];
    let (mut app, elements, log) = inert_page();
    // Tab passes the inert part. After the last element Chrome goes on to
    // its own toolbar; a Div window has none, so only the page is compared.
    let mut tab = Vec::new();
    for _ in 0..2 {
        app.press(Key::Tab);
        tab.push(focused(&app));
    }
    assert_eq!(
        json!(tab),
        json!(chrome["tab"].as_array().unwrap()[..2]),
        "Tab"
    );
    app.document()
        .focused_element()
        .unwrap()
        .map(|e| e.blur().unwrap());
    // Div's `focus()` reports an element that can't take the focus.
    assert!(elements[2].focus().is_err());
    assert_eq!(focused(&app), chrome["focus_call"], "focus()");
    log.borrow_mut().clear();
    let inner = &chrome["boxes"]["inner"];
    click_at(
        &mut app,
        (inner[0].as_f64().unwrap() + inner[2].as_f64().unwrap() / 2.0) as f32,
        (inner[1].as_f64().unwrap() + inner[3].as_f64().unwrap() / 2.0) as f32,
    );
    assert_eq!(
        json!({"events": take(&log), "focused": focused(&app)}),
        json!({
            "events": without_window_focus(&chrome["click_inner"]["events"]),
            "focused": chrome["click_inner"]["focused"],
        }),
        "a press on inert content"
    );
    let para = &chrome["boxes"]["para"];
    let y = (para[1].as_f64().unwrap() + 10.0) as f32;
    app.drag(
        Point::new(2.0, f64::from(y)),
        Point::new(100.0, f64::from(y)),
        4,
    );
    let selection = app.document().selection().text().unwrap();
    assert_eq!(json!(selection), chrome["drag_para"]["selection"], "drag");
    let find = |app: &TestApp, text| app.document().find(text, FindOptions::default()).unwrap();
    app.document().selection().clear().unwrap();
    assert_eq!(json!(find(&app, "Inert words")), chrome["find_inert"]);
    assert_eq!(json!(find(&app, "field text")), chrome["find_field_text"]);
    app.document().selection().clear().unwrap();
    assert_eq!(json!(find(&app, "Live words")), chrome["find_live"]);
    assert_eq!(
        json!(app.document().selection().text().unwrap()),
        chrome["find_live_selection"]
    );
}

#[test]
fn a_focused_element_that_becomes_inert_loses_the_focus() {
    let chrome = &oracle()["results"]["inert"]["focused_becomes_inert"];
    let (mut app, elements, log) = inert_page();
    elements[1].remove_attribute("inert").unwrap();
    app.advance_frame(16.0);
    elements[3].focus().unwrap();
    log.borrow_mut().clear();
    elements[1].set_attribute("inert", "").unwrap();
    app.advance_frame(16.0);
    app.advance_frame(16.0);
    assert_eq!(
        json!({"focused": focused(&app), "events": take(&log)}),
        json!({"focused": chrome["focused"], "events": chrome["events"]})
    );
}

#[test]
fn a_details_without_a_summary_shows_and_opens_its_own() {
    let chrome = &oracle()["results"]["details"];
    let (mut app, elements, log) = page(&[
        ("button", &[("id", "first")], "first", None),
        ("details", &[("id", "details")], "", None),
        ("p", &[("id", "content")], "content", Some(1)),
        ("p", &[("id", "next")], "next", None),
    ]);
    let rect = |element: &Element| {
        let rect = element.bounding_rect().unwrap().unwrap();
        json!([rect.x, rect.y, rect.width, rect.height])
    };
    // The capture's whole numbers as the floats Div gives.
    let floats = |value: &Value| {
        json!(value
            .as_array()
            .unwrap()
            .iter()
            .map(|number| number.as_f64().unwrap() as f32)
            .collect::<Vec<_>>())
    };
    assert_eq!(rect(&elements[1]), floats(&chrome["closed"]), "closed");
    let mut tab = Vec::new();
    for _ in 0..2 {
        app.press(Key::Tab);
        tab.push(focused(&app));
    }
    assert_eq!(json!(tab), chrome["tab"], "Tab");
    app.document()
        .focused_element()
        .unwrap()
        .map(|e| e.blur().unwrap());
    log.borrow_mut().clear();
    let (left, top) = (
        chrome["closed"][0].as_f64().unwrap() as f32,
        chrome["closed"][1].as_f64().unwrap() as f32,
    );
    click_at(&mut app, left + 10.0, top + 10.0);
    app.advance_frame(16.0);
    let open = |element: &Element| element.get_attribute("open").unwrap().is_some();
    assert_eq!(
        json!({
            "events": take(&log),
            "open": open(&elements[1]),
            "box": rect(&elements[1]),
            "content": rect(&elements[2]),
            "focused": focused(&app),
        }),
        json!({
            "events": without_window_focus(&chrome["click"]["events"]),
            "open": chrome["click"]["open"],
            "box": floats(&chrome["click"]["box"]),
            "content": floats(&chrome["click"]["content"]),
            "focused": chrome["click"]["focused"],
        }),
        "a press on the summary line"
    );
    for (name, x) in [("click_again", left + 10.0), ("click_far", left + 300.0)] {
        click_at(&mut app, x, top + 10.0);
        app.advance_frame(16.0);
        assert_eq!(
            json!({"events": take(&log), "open": open(&elements[1])}),
            json!({
                "events": without_window_focus(&chrome[name]["events"]),
                "open": chrome[name]["open"],
            }),
            "{name}"
        );
    }
    // A press on the content doesn't close it.
    click_at(&mut app, left + 10.0, top + 40.0);
    app.advance_frame(16.0);
    assert!(open(&elements[1]));
    // Enter on the focused details opens and closes it.
    elements[1].focus().unwrap();
    app.press(Key::Enter);
    app.advance_frame(16.0);
    assert!(!open(&elements[1]));
}

fn search_page() -> (TestApp, Vec<Element>, Log) {
    page(&[
        (
            "input",
            &[
                ("type", "search"),
                ("id", "search"),
                ("value", "abc"),
                ("style", "width: 200px"),
            ],
            "",
            None,
        ),
        ("input", &[("id", "other"), ("value", "other")], "", None),
    ])
}

#[test]
fn a_search_field_clears_from_its_button_and_escape() {
    let chrome = &oracle()["results"]["search"];
    for state in ["focused", "unfocused"] {
        for (inset, expected) in chrome[state].as_object().unwrap() {
            let (mut app, elements, log) = search_page();
            let field = &elements[0];
            if state == "focused" {
                field.focus().unwrap();
                app.advance_frame(16.0);
                log.borrow_mut().clear();
            }
            let rect = field.bounding_rect().unwrap().unwrap();
            let inset: f32 = inset.parse().unwrap();
            click_at(
                &mut app,
                rect.x + rect.width - inset,
                rect.y + rect.height / 2.0,
            );
            assert_eq!(
                json!({
                    "value": field.control_value().unwrap().unwrap_or_default(),
                    "events": take(&log),
                    "focused": focused(&app),
                }),
                json!({
                    "value": expected["value"],
                    "events": without_window_focus(&expected["events"]),
                    "focused": expected["focused"],
                }),
                "{state}, {inset}px inside the right edge"
            );
        }
    }
    for (key, name) in [(Key::Enter, "key_enter"), (Key::Escape, "key_escape")] {
        let (mut app, elements, log) = search_page();
        elements[0].focus().unwrap();
        app.advance_frame(16.0);
        log.borrow_mut().clear();
        app.press(key);
        app.advance_frame(16.0);
        assert_eq!(
            json!({
                "value": elements[0].control_value().unwrap().unwrap_or_default(),
                "events": take(&log),
            }),
            json!({
                "value": chrome[name]["value"],
                "events": without_window_focus(&chrome[name]["events"]),
            }),
            "{name}"
        );
    }
}

#[test]
fn a_held_number_arrow_steps_again_after_250ms_then_every_50ms() {
    let chrome = &oracle()["results"]["number"];
    // The capture's own timing: the first repeat after about 250ms, then
    // steps about 50ms apart (Chrome's timer wakes a few ms late).
    let times: Vec<f64> = chrome["input_times"]
        .as_array()
        .unwrap()
        .iter()
        .map(|time| time.as_f64().unwrap())
        .collect();
    assert_eq!((times[1] / 50.0).floor() * 50.0, 250.0);
    let mut gaps: Vec<f64> = times[1..]
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect();
    gaps.sort_by(f64::total_cmp);
    assert_eq!((gaps[gaps.len() / 2] / 10.0).round() * 10.0, 50.0);

    let (mut app, elements, log) = page(&[(
        "input",
        &[
            ("type", "number"),
            ("id", "number"),
            ("value", "0"),
            ("style", "width: 120px; height: 24px; font: 16px sans-serif"),
        ],
        "",
        None,
    )]);
    let field = &elements[0];
    let rect = field.bounding_rect().unwrap().unwrap();
    let arrow = Point::new(
        f64::from(rect.x + rect.width - 6.0),
        f64::from(rect.y + rect.height / 4.0),
    );
    app.pointer_move(arrow, Modifiers::NONE);
    app.pointer_down(arrow, MouseButton::Main, Modifiers::NONE);
    let held = chrome["held_ms"].as_f64().unwrap();
    let frames = (held / 16.0).round() as usize;
    app.advance_frames(frames, 16.0);
    app.pointer_up(arrow, MouseButton::Main, Modifiers::NONE);
    app.advance_frame(16.0);
    assert_eq!(
        json!(field.control_value().unwrap().unwrap_or_default()),
        chrome["value"],
        "the value after the arrow was held {held}ms"
    );
    let events = take(&log);
    let not_input: Vec<&Value> = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry[0] != "input")
        .collect();
    let chrome_not_input: Vec<Value> = chrome["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry[0] != "input")
        .map(|entry| json!([entry[0], entry[1]]))
        .collect();
    assert_eq!(json!(not_input), json!(chrome_not_input));
}

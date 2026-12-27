//! HTML drag and drop against pinned Windows Chromium 147:
//! `tests/fidelity/fixtures/drag-drop-v1/chromium-windows.json`, which
//! `tools/qualification/capture_drag_drop_oracle.py` records.
//!
//! The capture drives Chromium's drag through the DevTools input domain, so
//! two parts of it are the capture's own and are not compared:
//! - The drag events' `buttons`: DevTools drag events carry no button
//!   state, so Chromium reports 0, where Div reports the button held.
//! - `drag` and `dragover`: the capture's steps come from DevTools, and
//!   Chromium sends these two from its browser process on its own timing,
//!   so a step's `dragover` comes late or not at all when the target
//!   changes, and a drop can follow one more `drag`. Div sends both at
//!   every step, as HTML says; `every_step_sends_drag_and_dragover` checks
//!   that.
//!
//! Everything else is compared exactly: which events, in which order, at
//! which target and point, and the `DataTransfer` each one sees.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element, Event, Key, KeyEventType, Modifiers, MouseButton, MouseEventType};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/drag-drop-v1/chromium-windows.json");

const BOX: &str = "position: absolute; width: 160px; height: 60px; margin: 0";

const DRAG_EVENTS: [&str; 7] = [
    "dragstart",
    "drag",
    "dragenter",
    "dragover",
    "dragleave",
    "drop",
    "dragend",
];

struct Page {
    document: Document,
    log: Rc<RefCell<Vec<Value>>>,
}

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

fn whole(value: f64) -> Value {
    if value.fract() == 0.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn data_of(event: &Event) -> Value {
    let Some(data) = event.data_transfer() else {
        return Value::Null;
    };
    json!({
        "types": data.types(),
        "dropEffect": data.drop_effect(),
        "effectAllowed": data.effect_allowed(),
        "text": data.get_data("text/plain"),
        "files": data
            .files()
            .iter()
            .map(|file| json!([file.name, file.size, file.mime_type]))
            .collect::<Vec<_>>(),
    })
}

impl Page {
    fn new(mode: &Value) -> Self {
        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        for (id, left, top) in [("src", 20, 20), ("dst", 300, 20), ("other", 300, 200)] {
            let element = Element::create(&document, "div").unwrap();
            element.set_attribute("id", id).unwrap();
            element
                .set_attribute("style", &format!("{BOX}; left: {left}px; top: {top}px"))
                .unwrap();
            if id == "src" {
                element.set_attribute("draggable", "true").unwrap();
            }
            element.set_text(id).unwrap();
            body.append_child(&element).unwrap();
        }
        let log: Rc<RefCell<Vec<Value>>> = Rc::default();
        for kind in [
            "pointerdown",
            "mousedown",
            "pointerup",
            "mouseup",
            "click",
            "pointercancel",
            "pointerover",
            "pointerout",
            "pointerleave",
            "mouseover",
            "mouseout",
            "pointermove",
            "mousemove",
        ] {
            let log = log.clone();
            document
                .on_capture(kind, move |event| {
                    let info = event.mouse_info().unwrap();
                    log.borrow_mut().push(json!([
                        event.event_type,
                        name_of(event.target()),
                        whole(info.client.x),
                        whole(info.client.y),
                        info.buttons.bits()
                    ]))
                })
                .unwrap();
        }
        let cancel_start = mode["cancelStart"].as_bool().unwrap_or(false);
        let effect_allowed = mode["effectAllowed"].as_str().map(str::to_owned);
        let accept = mode["accept"].as_str().map(str::to_owned);
        let drop_effect = mode["dropEffect"].as_str().map(str::to_owned);
        for kind in DRAG_EVENTS {
            let log = log.clone();
            let effect_allowed = effect_allowed.clone();
            let accept = accept.clone();
            let drop_effect = drop_effect.clone();
            document
                .on_capture(kind, move |event| {
                    let data = event.data_transfer().unwrap();
                    let target = name_of(event.target());
                    if kind == "dragstart" {
                        if cancel_start {
                            event.prevent_default();
                        } else {
                            data.set_data("text/plain", "hello");
                            if let Some(effect) = &effect_allowed {
                                data.set_effect_allowed(effect);
                            }
                        }
                    }
                    if matches!(kind, "dragover" | "dragenter")
                        && accept
                            .as_deref()
                            .is_some_and(|accept| target == json!(accept))
                    {
                        event.prevent_default();
                        if let Some(effect) = &drop_effect {
                            data.set_drop_effect(effect);
                        }
                    }
                    if kind == "drop" {
                        event.prevent_default();
                    }
                    let info = event.mouse_info().unwrap();
                    log.borrow_mut().push(json!([
                        kind,
                        target,
                        whole(info.client.x),
                        whole(info.client.y),
                        info.buttons.bits(),
                        data_of(event)
                    ]))
                })
                .unwrap();
        }
        document.update_all().unwrap();
        Page { document, log }
    }

    fn mouse(&self, kind: MouseEventType, (x, y): (f32, f32), button: MouseButton) {
        self.document
            .dispatch_mouse_event(kind, x, y, button, Modifiers::NONE)
            .unwrap();
    }

    fn take_log(&self) -> Vec<Value> {
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

fn point(value: &Value) -> (f32, f32) {
    (
        value[0].as_f64().unwrap() as f32,
        value[1].as_f64().unwrap() as f32,
    )
}

/// Run a mouse scenario as the capture did.
fn run_mouse(scenario: &Value) -> Vec<Value> {
    let page = Page::new(&scenario["mode"]);
    page.mouse(MouseEventType::Move, (100.0, 50.0), MouseButton::Main);
    page.take_log();
    page.mouse(MouseEventType::Down, (100.0, 50.0), MouseButton::Main);
    let moves: Vec<(f32, f32)> = scenario["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    let started = scenario["drag_started_after_moves"].as_u64();
    let mouse_moves = started.map_or(moves.len(), |count| count as usize);
    for &at in &moves[..mouse_moves] {
        page.mouse(MouseEventType::Move, at, MouseButton::Main);
    }
    let drags: Vec<(f32, f32)> = scenario["drags"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    if started.is_some() {
        for &at in &drags {
            page.mouse(MouseEventType::Move, at, MouseButton::Main);
        }
    }
    let last = drags
        .last()
        .copied()
        .filter(|_| started.is_some())
        .unwrap_or(*moves.last().unwrap());
    match scenario["end"].as_str().unwrap() {
        "cancel" => page
            .document
            .dispatch_key(KeyEventType::Down, Key::Escape, Modifiers::NONE, false)
            .unwrap(),
        _ => page.mouse(MouseEventType::Up, last, MouseButton::Main),
    }
    page.document.update_all().unwrap();
    page.take_log()
}

fn dropped_file() -> PathBuf {
    let directory = std::env::temp_dir().join(format!("div-drag-drop-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("notes.txt");
    std::fs::write(&path, "twelve bytes").unwrap();
    path
}

/// Run a file scenario: a file dragged in at (200, 50), moved to (380, 50)
/// and dropped or taken away there.
fn run_file(scenario: &Value) -> Vec<Value> {
    let page = Page::new(&json!({"accept": "dst"}));
    let files = [dropped_file()];
    let document = &page.document;
    document
        .dispatch_file_drag_move(200.0, 50.0, &files, Modifiers::NONE)
        .unwrap();
    document
        .dispatch_file_drag_move(380.0, 50.0, &files, Modifiers::NONE)
        .unwrap();
    match scenario["end"].as_str().unwrap() {
        "drop" => document
            .dispatch_file_drop(380.0, 50.0, &files, Modifiers::NONE)
            .unwrap(),
        _ => document.dispatch_file_drag_cancel().unwrap(),
    }
    document.update_all().unwrap();
    page.take_log()
}

/// The log without what the capture can't show: `dragover`, and the drag
/// events' buttons while the drag moves.
fn comparable(log: &[Value]) -> Vec<Value> {
    log.iter()
        .filter(|entry| entry[0] != "dragover" && entry[0] != "drag")
        .map(|entry| {
            let mut entry = entry.clone();
            if matches!(entry[0].as_str(), Some("dragenter" | "dragleave")) {
                entry[4] = Value::Null;
            }
            entry
        })
        .collect()
}

#[test]
fn drag_and_drop_matches_windows_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let actual = if name.starts_with("file_") {
            run_file(scenario)
        } else {
            run_mouse(scenario)
        };
        let expected = scenario["log"].as_array().unwrap();
        let (actual, expected) = (comparable(&actual), comparable(expected));
        if actual != expected {
            failures.push(format!(
                "{name}:\n  div    {}\n  chrome {}",
                json!(actual),
                json!(expected)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_step_sends_drag_and_dragover() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let log = run_mouse(&oracle["scenarios"]["drop_accepted"]);
    let steps: Vec<(&str, &Value, &Value)> = log
        .iter()
        .filter(|entry| matches!(entry[0].as_str(), Some("drag" | "dragover")))
        .map(|entry| (entry[0].as_str().unwrap(), &entry[1], &entry[2]))
        .collect();
    // Three moves, each a `drag` at the source then a `dragover` at what is
    // under the pointer; the protected data hides the text.
    let expected = [
        ("drag", json!("src"), json!(200)),
        ("dragover", json!("HTML"), json!(200)),
        ("drag", json!("src"), json!(380)),
        ("dragover", json!("dst"), json!(380)),
        ("drag", json!("src"), json!(381)),
        ("dragover", json!("dst"), json!(381)),
    ];
    let expected: Vec<(&str, &Value, &Value)> = expected
        .iter()
        .map(|(name, target, x)| (*name, target, x))
        .collect();
    assert_eq!(steps, expected, "{}", json!(log));
}

#[test]
fn the_press_on_a_draggable_selects_no_text_and_no_click_follows_a_drop() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let log = run_mouse(&oracle["scenarios"]["drop_accepted"]);
    assert!(
        !log.iter()
            .any(|entry| matches!(entry[0].as_str(), Some("click" | "mouseup" | "pointerup"))),
        "{}",
        json!(log)
    );
}

/// A control inside a draggable element that uses the press itself keeps it:
/// the list box chooses, the arrow steps and the drop-down opens, and no drag
/// starts. A press beside them, or on a field's text, still drags.
#[test]
fn controls_in_a_draggable_element_keep_their_press() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let controls = oracle["controls"].as_object().unwrap();
    assert_eq!(controls.len(), 5);
    for (name, expected) in controls {
        let document = Document::new(800, 600).unwrap();
        document
            .set_style_preset(div::StylePreset::BROWSER)
            .unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        let add = |parent: &Element, tag: &str, attributes: &[(&str, &str)]| {
            let element = Element::create(&document, tag).unwrap();
            for (name, value) in attributes {
                element.set_attribute(name, value).unwrap();
            }
            parent.append_child(&element).unwrap();
            element
        };
        let place = |left: i32, top: i32, width: i32, height: i32| {
            format!(
                "position: absolute; left: {left}px; top: {top}px; width: {width}px; \
                 height: {height}px; box-sizing: border-box"
            )
        };
        let source = add(
            &body,
            "div",
            &[("draggable", "true"), ("style", &place(20, 20, 260, 200))],
        );
        let list = add(
            &source,
            "select",
            &[
                ("size", "4"),
                ("id", "list"),
                ("style", &place(0, 0, 100, 80)),
            ],
        );
        let num = add(
            &source,
            "input",
            &[
                ("id", "num"),
                ("type", "number"),
                ("value", "5"),
                ("style", &place(0, 100, 100, 30)),
            ],
        );
        let drop = add(
            &source,
            "select",
            &[("id", "drop"), ("style", &place(120, 0, 100, 30))],
        );
        for (select, labels) in [(&list, &["a", "b", "c", "d"][..]), (&drop, &["a", "b"][..])] {
            for label in labels {
                add(select, "option", &[]).set_text(label).unwrap();
            }
        }
        let started = Rc::new(std::cell::Cell::new(false));
        document
            .on_capture("dragstart", {
                let started = started.clone();
                move |_| started.set(true)
            })
            .unwrap();
        document.update_all().unwrap();
        let state = || {
            let selected = list.selected_indices().unwrap();
            let focus = ["list", "num", "drop"]
                .into_iter()
                .zip([&list, &num, &drop])
                .find(|(_, element)| element.has_focus().unwrap())
                .map_or("", |(id, _)| id);
            json!({
                "list": selected.first().map_or(-1, |index| *index as i64),
                "num": num.control_value().unwrap(),
                "open": drop.is_picker_open().unwrap(),
                "focus": focus,
            })
        };
        let mouse = |kind, (x, y): (f32, f32)| {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        };
        let (x, y) = point(&expected["press"]);
        let (step_x, step_y) = point(&expected["step"]);
        mouse(MouseEventType::Move, (x, y));
        mouse(MouseEventType::Down, (x, y));
        assert_eq!(state(), expected["pressed"], "{name}: pressed");
        for index in 1..5 {
            let index = index as f32;
            mouse(
                MouseEventType::Move,
                (x + step_x * index, y + step_y * index),
            );
        }
        assert_eq!(state(), expected["moved"], "{name}: moved");
        assert_eq!(json!(started.get()), expected["dragstart"], "{name}: drag");
    }
}

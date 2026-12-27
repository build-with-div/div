//! The keyboard, the pointer and the pickers of native controls against
//! pinned Chromium 147: `tests/fidelity/fixtures/native-popups-v1`, captured
//! by `tools/qualification/capture_native_popups_oracle.py`.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{
    Document, Element, Error, Key, KeyEventType, LogicalSize, Modifiers, MouseButton, Point,
    PointerInput, PointerInputKind, StylePreset,
};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::rc::Rc;

const CONTROLS: &str =
    include_str!("../../../tests/fidelity/fixtures/native-popups-v1/controls-linux.json");
const VALUES: &str =
    include_str!("../../../tests/fidelity/fixtures/native-popups-v1/values-linux.json");
const PICKERS: &str =
    include_str!("../../../tests/fidelity/fixtures/native-popups-v1/pickers-linux.json");
const LISTS: &str =
    include_str!("../../../tests/fidelity/fixtures/native-popups-v1/lists-linux.json");

/// Steps where Div differs, as `case/step`, or whole cases, and why.
const GAPS: &[(&str, &str)] = &[
    (
        "range_coarse",
        "Chromium clamps the value again after each attribute; Div takes the middle once",
    ),
    (
        "range_drag/4",
        "the button comes up outside the window, where Chromium's `change` waits",
    ),
    (
        "select_click_option",
        "a press on an open list goes to the page in the capture: headless Chromium's popups take \
         no synthetic pointer",
    ),
    (
        "select_wheel/2",
        "Chromium ignores the first Enter after a wheel closed the list",
    ),
];

/// Cases that only measure how Chromium's colour picker moves: Div's picker
/// has an order and steps of its own.
fn measures_own_design(case: &str) -> bool {
    case.starts_with("color_open_moves") || case == "color_open_tabs"
}

/// Cases whose values are the look of Chromium's colour picker: how far an
/// arrow key goes and in what order Tab goes through it. Their values and
/// `input` events aren't compared.
fn is_own_design(case: &str) -> bool {
    case.starts_with("color_open")
}

fn drop_own_design(record: &mut Value) {
    let record = record.as_object_mut().unwrap();
    record.remove("values");
    let events = record["events"].as_array_mut().unwrap();
    events.retain(|event| event[0] != "input");
}

const EVENTS: &[&str] = &[
    "beforetoggle",
    "toggle",
    "cancel",
    "close",
    "command",
    "input",
    "change",
    "click",
    "submit",
    "keydown",
    "mousedown",
    "pointerdown",
    "pointerup",
    "mouseup",
    "keypress",
    "keyup",
    "focusin",
    "focusout",
];
const QUIET: &[&str] = &[
    "keydown",
    "mousedown",
    "pointerdown",
    "pointerup",
    "mouseup",
    "keypress",
    "keyup",
    "focusin",
    "focusout",
];

struct Page {
    app: TestApp,
    log: Rc<RefCell<Vec<Value>>>,
}

fn build(document: &Document, node: &Value) -> Element {
    let parts = node.as_array().unwrap();
    let element = Element::create(document, parts[0].as_str().unwrap()).unwrap();
    for (name, value) in parts[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for child in &parts[2..] {
        match child.as_str() {
            Some(text) => element.set_text(text).unwrap(),
            None => element.append_child(&build(document, child)).unwrap(),
        }
    }
    element
}

fn modifiers(names: Option<&Value>) -> Modifiers {
    let mut held = Modifiers::NONE;
    for name in names.and_then(Value::as_array).into_iter().flatten() {
        held |= match name.as_str().unwrap() {
            "alt" => Modifiers::ALT,
            "ctrl" => Modifiers::CTRL,
            "shift" => Modifiers::SHIFT,
            _ => Modifiers::META,
        };
    }
    held
}

fn key(name: &str) -> Key {
    match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "F4" => Key::Function(4),
        other => Key::Char(other.chars().next().unwrap()),
    }
}

/// The name of an error as script reads it.
fn error_name(error: &Error) -> &'static str {
    match error {
        Error::NotAllowed(_) => "NotAllowedError",
        Error::InvalidState(_) => "InvalidStateError",
        other => panic!("unexpected error {other}"),
    }
}

impl Page {
    fn new(case: &Value) -> Self {
        let app = TestApp::new(LogicalSize::new(400.0, 300.0)).style_preset(StylePreset::BROWSER);
        let document = app.document().clone();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let log: Rc<RefCell<Vec<Value>>> = Rc::default();
        let trace: Vec<String> = case["trace"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|name| name.as_str().unwrap().to_owned())
            .collect();
        for name in EVENTS {
            let (log, on) = (log.clone(), case["on"].clone());
            let shown = !QUIET.contains(name) || trace.iter().any(|other| other == name);
            document
                .on_capture(name, move |event| {
                    let target = event.target().unwrap();
                    let id = match target.get_attribute("id").unwrap() {
                        Some(id) if !id.is_empty() => id,
                        _ => target.local_name().unwrap().unwrap_or_default(),
                    };
                    if on[format!("{name}:{id}")] == "preventDefault" {
                        event.prevent_default();
                    }
                    if shown {
                        log.borrow_mut().push(json!([name, id]));
                    }
                })
                .unwrap();
        }
        for node in case["tree"].as_array().unwrap() {
            document
                .body()
                .append_child(&build(&document, node))
                .unwrap();
        }
        let mut page = Self { app, log };
        page.settle();
        page
    }

    fn settle(&mut self) {
        self.app.advance_frame(16.0);
        self.app.run_ready_tasks();
        self.app.advance_frame(16.0);
    }

    fn center(&self, id: &str) -> Point {
        self.app.center_of(&self.app.by_id(id))
    }

    fn pointer(&mut self, kind: PointerInputKind, at: Point, button: MouseButton, held: Modifiers) {
        let input = PointerInput::mouse(kind, at.x as f32, at.y as f32);
        let input = input.with_button(button).with_modifiers(held);
        self.app.document().dispatch_pointer_input(input).unwrap();
    }

    fn step(&mut self, step: &Value) -> Option<Value> {
        let step = step.as_array().unwrap();
        let name = step[0].as_str().unwrap();
        let id = step
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let number = |index: usize| step[index].as_f64().unwrap();
        let main = MouseButton::Main;
        match name {
            "key" => {
                let held = modifiers(step.get(2));
                let document = self.app.document().clone();
                document
                    .dispatch_key(KeyEventType::Down, key(&id), held, false)
                    .unwrap();
                document
                    .dispatch_key(KeyEventType::Up, key(&id), held, false)
                    .unwrap();
            }
            // The short waits let Chromium's popup catch up, which Div's does
            // with the next frame. The long ones end a typed word.
            "wait" if number(1) < 1000.0 => {}
            "wait" => std::thread::sleep(std::time::Duration::from_millis(number(1) as u64)),
            "wheel_at" => {
                let at = Point::new(number(1), number(2));
                self.app.wheel(at, Point::new(0.0, number(3)));
            }
            "press_at" | "release_at" | "move_at" | "click_at" | "press" | "release" | "move"
            | "click" | "right_press" | "right_release" => {
                let (mut at, held) = if name.ends_with("_at") {
                    (Point::new(number(1), number(2)), Modifiers::NONE)
                } else {
                    (self.center(&id), modifiers(step.get(2)))
                };
                // Only a synthetic pointer presses outside the window. It
                // reaches the root element, as an empty place inside does.
                if at.x >= 400.0 || at.y >= 300.0 {
                    let drags = name.contains("move") || name.contains("release");
                    at = if drags {
                        Point::new(399.0, at.y.min(299.0))
                    } else {
                        Point::new(390.0, 290.0)
                    };
                }
                let button = if name.starts_with("right") {
                    MouseButton::Secondary
                } else {
                    main
                };
                self.pointer(PointerInputKind::Move, at, main, held);
                if name.contains("press") || name.contains("click") {
                    self.pointer(PointerInputKind::Down, at, button, held);
                }
                if name.contains("release") || name.contains("click") {
                    self.pointer(PointerInputKind::Up, at, button, held);
                }
            }
            "focus" => self.app.by_id(&id).focus().unwrap(),
            "blur" => self.app.by_id(&id).blur().unwrap(),
            "select" => {
                let field = self.app.by_id(&id);
                let end = field.control_display_value().unwrap().unwrap().len();
                field.set_selection(0, end).unwrap();
            }
            "remove" => self.app.by_id(&id).remove().unwrap(),
            "insert" => {
                let node = match step[3].as_str() {
                    Some(moved) => self.app.by_id(moved),
                    None => build(self.app.document(), &step[3]),
                };
                let parent = self.app.by_id(&id);
                match step[2].as_str() {
                    Some(before) => parent.insert_before(&node, &self.app.by_id(before)),
                    None => parent.append_child(&node),
                }
                .unwrap();
            }
            "text" => {
                let text = step[2].as_str().unwrap();
                self.app.by_id(&id).set_text(text).unwrap();
            }
            "together" => {
                for step in &step[1..] {
                    self.step(step);
                }
            }
            "attr" => {
                let element = self.app.by_id(&id);
                let name = step[2].as_str().unwrap();
                match step[3].as_str() {
                    Some(value) => element.set_attribute(name, value).unwrap(),
                    None => {
                        element.remove_attribute(name).unwrap();
                    }
                }
            }
            "set" => {
                let element = self.app.by_id(&id);
                match step[2].as_str().unwrap() {
                    "value" => element
                        .set_control_value(step[3].as_str().unwrap())
                        .unwrap(),
                    "selectedIndex" => {
                        let at = usize::try_from(step[3].as_i64().unwrap()).ok();
                        element.set_selected_indices(at.as_slice()).unwrap();
                    }
                    "selected" => self
                        .app
                        .by_id("s")
                        .set_selected_indices(&[id[1..].parse::<usize>().unwrap() - 1])
                        .unwrap(),
                    "valueAsNumber" => element.set_value_as_number(number(3)).unwrap(),
                    other => panic!("{other}"),
                }
            }
            "read" => {}
            "read_number" => {
                return self
                    .app
                    .by_id(&id)
                    .value_as_number()
                    .unwrap()
                    .map(|n| json!(n as i64))
            }
            "call" => {
                let element = self.app.by_id(&id);
                let count = step.get(3).and_then(Value::as_i64).unwrap_or(1) as i32;
                let result = match step[2].as_str().unwrap() {
                    "stepUp" => element.step_up(count),
                    "stepDown" => element.step_down(count),
                    "showPicker" => element.show_picker(),
                    other => panic!("{other}"),
                };
                return result.err().map(|error| json!(error_name(&error)));
            }
            other => panic!("unknown step {other}"),
        }
        None
    }

    /// What the capture recorded after a step.
    fn record(&mut self, expected: &Value) -> Value {
        let mut values = Map::new();
        for name in expected["values"].as_object().unwrap().keys() {
            let (id, what) = name.split_once('.').unwrap_or((name, "value"));
            let Some(control) = self.app.find_id(id) else {
                continue;
            };
            let value = match what {
                "index" => json!(control.selected_index().unwrap().map_or(-1, |at| at as i64)),
                "bad" => json!(control.validity().unwrap().bad_input),
                _ if control.get_attribute("multiple").unwrap().is_some() => {
                    let options = self
                        .app
                        .document()
                        .elements_of_kind(div::ElementTag::Option);
                    let options = options.unwrap();
                    let chosen = control.selected_indices().unwrap();
                    let value = |at: &usize| options[*at].get_attribute("value").unwrap();
                    json!(chosen.iter().map(value).collect::<Vec<_>>())
                }
                // A checkbox without a value has `on` for one (HTML).
                _ if control.get_attribute("type").unwrap().as_deref() == Some("checkbox") => {
                    json!(control
                        .get_attribute("value")
                        .unwrap()
                        .unwrap_or("on".into()))
                }
                _ => json!(control.control_value().unwrap().unwrap_or_default()),
            };
            values.insert(name.clone(), value);
        }
        let focus = self.app.document().focused_element().unwrap();
        let focus = focus.and_then(|element| element.get_attribute("id").unwrap());
        let mut record = json!({
            "events": self.log.borrow_mut().drain(..).collect::<Vec<_>>(),
            "open": [],
            "focus": focus,
            "values": values,
        });
        let mut open = Vec::new();
        for id in expected["values"].as_object().unwrap().keys() {
            if let Some(control) = self.app.find_id(id) {
                if control.is_picker_open().unwrap() {
                    open.push(json!(id));
                }
            }
        }
        if !open.is_empty() {
            record["expanded"] = json!(open);
        }
        record
    }
}

fn compare(fixture: &str) {
    let fixture: Value = serde_json::from_str(fixture).unwrap();
    let mut problems = Vec::new();
    for (name, case) in fixture["cases"].as_object().unwrap() {
        if measures_own_design(name) || GAPS.iter().any(|(gap, _)| gap == name) {
            continue;
        }
        if std::env::var("DIV_CASE").is_ok_and(|only| !name.contains(&only)) {
            continue;
        }
        let mut page = Page::new(case);
        let steps = case["steps"].as_array().unwrap().iter();
        for (index, (step, expected)) in steps.zip(case["records"].as_array().unwrap()).enumerate()
        {
            let result = page.step(step);
            page.settle();
            let mut actual = page.record(expected);
            if let Some(result) = result {
                actual["result"] = result;
            }
            let mut expected = expected.clone();
            if is_own_design(name) {
                drop_own_design(&mut expected);
                drop_own_design(&mut actual);
            }
            let place = format!("{name}/{index}");
            let known = GAPS.iter().any(|(gap, _)| *gap == place);
            if (actual != expected) != known {
                problems.push(format!(
                    "{place} {step}\n  chromium {expected}\n  div      {actual}"
                ));
                if actual != expected {
                    break;
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} steps differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn native_controls_do_what_chromium_records() {
    compare(CONTROLS);
}

#[test]
fn open_pickers_do_what_chromium_records() {
    compare(PICKERS);
}

#[test]
fn open_lists_follow_their_options_as_chromium_records() {
    compare(LISTS);
}

/// What setting `value` makes of a text, and `valueAsNumber` of the result.
#[test]
fn values_are_sanitized_as_chromium_records() {
    let fixture: Value = serde_json::from_str(VALUES).unwrap();
    let app = TestApp::new(LogicalSize::new(400.0, 300.0)).style_preset(StylePreset::BROWSER);
    let mut problems = Vec::new();
    let mut count = 0;
    for (kind, sets) in fixture["cases"].as_object().unwrap() {
        for set in sets.as_array().unwrap() {
            for entry in set["values"].as_array().unwrap() {
                let field = Element::create(app.document(), "input").unwrap();
                field.set_attribute("type", kind).unwrap();
                for (name, value) in set["attributes"].as_object().unwrap() {
                    field.set_attribute(name, value.as_str().unwrap()).unwrap();
                }
                app.document().body().append_child(&field).unwrap();
                field.set_control_value(entry[0].as_str().unwrap()).unwrap();
                let value = field.control_value().unwrap().unwrap_or_default();
                let number = field.value_as_number().unwrap();
                count += 1;
                if entry[1] != value.as_str() || entry[2].as_f64() != number {
                    problems.push(format!(
                        "{kind} {} {entry} div [{value:?}, {number:?}]",
                        set["attributes"]
                    ));
                }
                field.remove().unwrap();
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} of {count} differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

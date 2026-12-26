//! What drags without a `draggable` attribute (a link, an image, selected
//! text) and a drop of text on a text field, against pinned Windows Chromium
//! 147: `tests/fidelity/fixtures/default-drag-v1/chromium-windows.json`,
//! which `tools/qualification/capture_default_drag_oracle.py` records.
//!
//! Named differences, each set aside below where it applies:
//! - Div sends events to elements only, so a selection's `dragstart` and
//!   `dragend` go to the paragraph, where Chromium sends them to its text.
//! - A selection's `text/html` is its escaped text, without Chromium's
//!   inline styles; an image drag carries no file.
//! - Chromium's drop sees the formats in the order the system gives them
//!   back, so they are compared as a set.
//! - Div sends `dragover` at every step (drag_drop.rs); Chromium skips the
//!   one of the step a drag enters from, so only the last `dragover`
//!   before the drop is compared.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{Element, LogicalSize, Modifiers, MouseButton, Point, StylePreset};
use div_style::stylesheet::StyleSheet;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/default-drag-v1/chromium-windows.json");

const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGP4z8DAwMDAxAAABCUBBGwCWl0AAAAASUVORK5CYII=";

const CSS: &str = "
body { margin: 0; font: 16px/20px sans-serif; }
#link, #pic, #para, #plain, #nodrag, #field, #area { position: absolute; left: 20px; margin: 0; }
#link { top: 20px; }
#pic { top: 60px; width: 40px; height: 40px; }
#para { top: 120px; }
#plain { top: 160px; }
#nodrag { top: 200px; }
#field { top: 260px; width: 200px; }
#area { top: 300px; width: 200px; height: 40px; }
";

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

type Log = Rc<RefCell<Vec<Value>>>;

const LOGGED: [&str; 19] = [
    "pointerdown",
    "mousedown",
    "pointerup",
    "mouseup",
    "click",
    "pointercancel",
    "focus",
    "blur",
    "select",
    "selectstart",
    "change",
    "beforeinput",
    "input",
    "dragstart",
    "dragenter",
    "dragover",
    "dragleave",
    "drop",
    "dragend",
];

fn name_of(element: Option<Element>) -> Value {
    let Some(element) = element else {
        return Value::Null;
    };
    match element.get_attribute("id").unwrap() {
        Some(id) => json!(id),
        None => json!(element
            .local_name()
            .unwrap()
            .unwrap_or_default()
            .to_uppercase()),
    }
}

struct Page {
    app: TestApp,
    log: Log,
    by_id: Vec<(&'static str, Element)>,
}

impl Page {
    fn get(&self, id: &str) -> &Element {
        &self.by_id.iter().find(|(name, _)| *name == id).unwrap().1
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.log.borrow_mut())
    }

    fn state(&self) -> Value {
        let document = self.app.document();
        let field = self.get("field");
        let active = document
            .focused_element()
            .unwrap()
            .map_or(json!("BODY"), |element| name_of(Some(element)));
        let (start, end) = field.selection().unwrap().unwrap_or((0, 0));
        json!({
            "field": field.control_value().unwrap().unwrap_or_default(),
            "area": self.get("area").control_value().unwrap().unwrap_or_default(),
            "active": active,
            "fieldSelection": [start, end],
        })
    }
}

fn page(select_words: bool) -> Page {
    let mut app = TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
    let document = app.document().clone();
    document
        .adopt_stylesheet(&StyleSheet::from_css(CSS).0)
        .unwrap();
    let mut by_id = Vec::new();
    for (id, tag, attributes, text) in [
        (
            "link",
            "a",
            &[("href", "https://example.com/page")][..],
            "a link",
        ),
        ("pic", "img", &[("src", PIXEL), ("alt", "red")][..], ""),
        ("para", "p", &[][..], "drag these words please"),
        ("plain", "p", &[][..], "plain words here"),
        (
            "nodrag",
            "a",
            &[("href", "https://example.com/no"), ("draggable", "false")][..],
            "no drag",
        ),
        ("field", "input", &[("value", "abcd")][..], ""),
        ("area", "textarea", &[][..], ""),
    ] {
        let element = Element::create(&document, tag).unwrap();
        element.set_attribute("id", id).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        if !text.is_empty() {
            element.set_text(text).unwrap();
        }
        document.body().append_child(&element).unwrap();
        by_id.push((id, element));
    }
    let log: Log = Rc::default();
    for kind in LOGGED {
        let log = log.clone();
        document
            .on_capture(kind, move |event| {
                let mut entry = vec![json!(kind), name_of(event.target())];
                if let Some(info) = event.input_info() {
                    entry.push(json!(info.input_type().as_str()));
                    entry.push(json!(info.data()));
                }
                if let Some(data) = event.data_transfer() {
                    let types = data.types();
                    let values: serde_json::Map<String, Value> = types
                        .iter()
                        .filter(|format| *format != "Files")
                        .map(|format| (format.clone(), json!(data.get_data(format))))
                        .collect();
                    entry.push(json!({
                        "types": types,
                        "effectAllowed": data.effect_allowed(),
                        "dropEffect": data.drop_effect(),
                        "data": values,
                    }));
                }
                log.borrow_mut().push(json!(entry));
            })
            .unwrap();
    }
    app.advance_frame(16.0);
    if select_words {
        let para = &by_id[2].1;
        let text = div::Node::from(para).first_child().unwrap().unwrap();
        document
            .selection()
            .set_base_and_extent(&text, 5, &text, 16)
            .unwrap();
    }
    app.advance_frame(16.0);
    log.borrow_mut().clear();
    Page { app, log, by_id }
}

/// Press at `(x, y)` and move right a pixel at a time until a drag starts:
/// the move that started it, or `None` after 12 moves and a release.
fn press_and_move(page: &mut Page, x: f64, y: f64) -> Option<usize> {
    let app = &mut page.app;
    app.pointer_move(Point::new(x, y), Modifiers::NONE);
    page.log.borrow_mut().clear();
    app.pointer_down(Point::new(x, y), MouseButton::Main, Modifiers::NONE);
    for step in 1..=12 {
        app.pointer_move(Point::new(x + step as f64, y), Modifiers::NONE);
        if page
            .log
            .borrow()
            .iter()
            .any(|entry| entry[0] == "dragstart")
        {
            return Some(step);
        }
    }
    app.pointer_up(Point::new(x + 12.0, y), MouseButton::Main, Modifiers::NONE);
    None
}

/// The target of the last `dragover`.
fn last_dragover(log: &[Value]) -> Value {
    log.iter()
        .rev()
        .find(|entry| entry[0] == "dragover")
        .map_or(Value::Null, |entry| entry[1].clone())
}

/// Only what the capture logs, with the moves' events left out, and the
/// differences named at the top made alike: `text` is the element whose
/// text Chromium sends events to.
fn comparable(log: &[Value], selection: bool, text: &str) -> Vec<Value> {
    log.iter()
        .filter(|entry| {
            !matches!(
                entry[0].as_str(),
                Some("pointermove" | "mousemove" | "drag" | "dragover")
            )
        })
        .map(|entry| {
            let mut entry = entry.as_array().unwrap().clone();
            // Chromium's drag events carry the point; the capture's text
            // drops are compared without it.
            if matches!(
                entry[0].as_str(),
                Some("dragstart" | "dragenter" | "dragover" | "dragleave" | "drop" | "dragend")
            ) {
                // The capture records the data of these three only.
                let data = entry
                    .last()
                    .filter(|last| last.is_object())
                    .filter(|_| matches!(entry[0].as_str(), Some("dragstart" | "drop" | "dragend")))
                    .cloned();
                entry.truncate(2);
                if let Some(mut data) = data {
                    if let Some(types) = data["types"].as_array_mut() {
                        types.retain(|format| format != "Files");
                        types.sort_by_key(|format| format.to_string());
                    }
                    if selection {
                        data["data"].as_object_mut().unwrap().remove("text/html");
                    }
                    entry.push(data);
                }
            }
            if entry[1] == "#text" {
                entry[1] = json!(text);
            }
            json!(entry)
        })
        .collect()
}

fn chrome_log(log: &Value, selection: bool, text: &str) -> Vec<Value> {
    let log: Vec<Value> = log.as_array().unwrap().clone();
    comparable(&log, selection, text)
}

#[test]
fn links_images_and_selected_text_drag_by_default() {
    let chrome = &oracle()["results"]["starts"];
    for (name, select) in [
        ("link", false),
        ("image", false),
        ("selection", true),
        ("unselected_text", false),
        ("draggable_false_link", false),
    ] {
        let expected = &chrome[name];
        let mut page = page(select);
        let (x, y) = (
            expected["press"][0].as_f64().unwrap(),
            expected["press"][1].as_f64().unwrap(),
        );
        let started = press_and_move(&mut page, x, y);
        assert_eq!(
            json!(started),
            expected["started_after_moves"],
            "{name}: the move that starts the drag"
        );
        let log = page.take();
        let text = if name == "unselected_text" {
            "plain"
        } else {
            "para"
        };
        assert_eq!(
            comparable(&log, select, text),
            chrome_log(&expected["log"], select, text),
            "{name}: events"
        );
        if name == "selection" {
            let start = log.iter().find(|entry| entry[0] == "dragstart").unwrap();
            assert_eq!(
                start[2]["data"]["text/html"],
                json!("these words"),
                "Div's own text/html for a selection"
            );
        }
    }
}

#[test]
fn a_text_field_takes_dropped_text() {
    let chrome = &oracle()["results"]["drops"];
    let boxes = &oracle()["results"]["boxes"];
    let para = &boxes["para"];
    let from = (
        para[0].as_f64().unwrap() + 70.0,
        para[1].as_f64().unwrap() + para[3].as_f64().unwrap() / 2.0,
    );
    for name in [
        "field_middle",
        "field_end",
        "area",
        "link_into_field",
        "drop_prevented",
        "read_only",
    ] {
        let expected = &chrome[name];
        let selection = name != "link_into_field";
        let mut page = page(selection);
        if name == "drop_prevented" {
            page.get("field")
                .on("drop", |event| event.prevent_default())
                .unwrap();
        }
        if name == "read_only" {
            page.get("field").set_attribute("readonly", "").unwrap();
        }
        let start = if selection {
            from
        } else {
            let link = &boxes["link"];
            (
                link[0].as_f64().unwrap() + 10.0,
                link[1].as_f64().unwrap() + link[3].as_f64().unwrap() / 2.0,
            )
        };
        assert!(
            press_and_move(&mut page, start.0, start.1).is_some(),
            "{name}"
        );
        page.take();
        let point = match expected["point"].as_array() {
            Some(point) => (point[0].as_f64().unwrap(), point[1].as_f64().unwrap()),
            None => {
                let field = &boxes["field"];
                (
                    field[0].as_f64().unwrap() + 150.0,
                    field[1].as_f64().unwrap() + field[3].as_f64().unwrap() / 2.0,
                )
            }
        };
        let app = &mut page.app;
        app.pointer_move(Point::new(300.0, 400.0), Modifiers::NONE);
        app.pointer_move(Point::new(point.0, point.1), Modifiers::NONE);
        app.pointer_up(
            Point::new(point.0, point.1),
            MouseButton::Main,
            Modifiers::NONE,
        );
        app.advance_frame(16.0);
        let log = page.take();
        let mut state = page.state();
        let mut chrome_state = expected["state"].clone();
        chrome_state
            .as_object_mut()
            .unwrap()
            .retain(|key, _| key != "selection");
        // The link Div drags keeps no focus of its own here: see the log.
        assert_eq!(
            comparable(&log, selection, "para"),
            chrome_log(&expected["log"], selection, "para"),
            "{name}: events"
        );
        assert_eq!(
            last_dragover(&log),
            last_dragover(expected["log"].as_array().unwrap()),
            "{name}: the last dragover"
        );
        state["fieldSelection"] = state["fieldSelection"].clone();
        assert_eq!(state, chrome_state, "{name}: state");
    }
}

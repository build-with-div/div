//! Which elements with `contenteditable` take focus, against pinned Chromium
//! 147 (`tests/fidelity/fixtures/editing-host-focus-v1`, written by
//! `tools/qualification/capture_editing_host_focus_oracle.py`).

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{PointerInput, PointerInputKind, StylePreset, StyleSheet};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/editing-host-focus-v1/chromium-linux.json");

const PAGE: &str = "
body { margin: 0 }
div { width: 200px; height: 10px }
div > * { display: block; box-sizing: border-box; height: 10px; margin: 0 0 0 50%; width: 50%;
          padding: 0; border: 0 }
:focus-visible { flex-shrink: 7 }
";

fn page(oracle: &Value) -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
    )
    .unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::parse(PAGE).unwrap())
        .unwrap();
    for element in oracle["elements"].as_array().unwrap() {
        let id = element[0].as_str().unwrap();
        let tag = if ["button", "input", "a"].contains(&id) {
            id
        } else {
            "div"
        };
        let node = Element::create(&document, tag).unwrap();
        node.set_attribute("id", id).unwrap();
        for (name, value) in element[2].as_object().unwrap() {
            node.set_attribute(name, value.as_str().unwrap()).unwrap();
        }
        match element[1].as_str() {
            Some(parent) => by_id(&document, parent).append_child(&node).unwrap(),
            None => document.body().append_child(&node).unwrap(),
        }
    }
    document.begin_frame(0.0).unwrap();
    document
}

fn by_id(document: &Document, id: &str) -> Element {
    document.element_by_id(id).unwrap().unwrap()
}

/// The focused element's id and whether it matches `:focus-visible`.
fn focused(document: &Document, oracle: &Value) -> Value {
    document.begin_frame(16.0).unwrap();
    for element in oracle["elements"].as_array().unwrap() {
        let node = by_id(document, element[0].as_str().unwrap());
        if node.has_focus().unwrap() {
            let visible = node.computed_style().unwrap().flex_shrink == 7.0;
            return json!([element[0], visible]);
        }
    }
    Value::Null
}

#[test]
fn script_focuses_editing_hosts_as_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut wrong = Vec::new();
    for (id, expected) in oracle["script"].as_object().unwrap() {
        let document = page(&oracle);
        // An element that takes no focus leaves it where it is.
        let _ = by_id(&document, id).focus();
        let found = focused(&document, &oracle);
        if found != *expected {
            wrong.push(format!("{id}: {found}, Chromium {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_click_focuses_the_editing_host_as_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut wrong = Vec::new();
    for (id, expected) in oracle["click"].as_object().unwrap() {
        let document = page(&oracle);
        let at = |i: usize| expected[i].as_f64().unwrap() as f32;
        for kind in [PointerInputKind::Down, PointerInputKind::Up] {
            document
                .dispatch_pointer_input(PointerInput::mouse(kind, at(0), at(1)))
                .unwrap();
        }
        let found = focused(&document, &oracle);
        if id == "around-input" {
            // Chromium puts the caret in the nearest text, here the field's.
            // Div has no caret in edited text, and focuses the host.
            assert_eq!(expected[2], json!(["input", true]));
            assert_eq!(found, json!(["around-input", true]));
        } else if found != expected[2] {
            wrong.push(format!("{id}: {found}, Chromium {}", expected[2]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn tab_visits_editing_hosts_as_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = page(&oracle);
    by_id(&document, "before").focus().unwrap();
    let mut visited = Vec::new();
    for _ in oracle["tab"].as_array().unwrap() {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            document
                .dispatch_key(kind, Key::Tab, Modifiers::NONE, false)
                .unwrap();
        }
        visited.push(focused(&document, &oracle)[0].clone());
    }
    assert_eq!(json!(visited), oracle["tab"]);
}

#[test]
fn a_changed_attribute_moves_focus_as_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    for change in oracle["change"].as_array().unwrap() {
        let document = page(&oracle);
        let host = by_id(&document, "true");
        host.focus().unwrap();
        let name = change[0].as_str().unwrap();
        match change[1].as_str() {
            Some(value) => host.set_attribute(name, value).unwrap(),
            None => {
                host.remove_attribute(name).unwrap();
            }
        }
        assert_eq!(focused(&document, &oracle), change[2], "{change}");
    }
}

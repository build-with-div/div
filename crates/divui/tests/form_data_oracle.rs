//! Form entry lists and constraint validation against pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/form-data-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_form_data_oracle.py`. Each scenario is a
//! form, steps and a submitter. This test builds the same form through the
//! public API, performs the steps, and compares the entry list, every
//! control's flags and message, `check_validity` with its events, and the
//! events and focus of a submission.
//!
//! `KNOWN_DIFFERENCES` lists each part where Div differs, with its cause and
//! the value Div has there; every other part must equal Chromium's.

use div::prelude::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/form-data-v1/chromium-linux.json");

/// `scenario/part`, the value Div has there, and the cause.
const KNOWN_DIFFERENCES: &[(&str, &str, &str)] = &[
    (
        "entries_disabled/entries",
        r#"[["c","3"]]"#,
        "Div has no datalist element, so the test leaves out the one here and its field",
    ),
    (
        "entries_disabled/controls",
        r#"{"a":{"flags":[],"message":"","willValidate":false},"b":{"flags":[],"message":"","willValidate":false},"c":{"flags":[],"message":"","willValidate":false}}"#,
        "the same missing datalist",
    ),
];

type Elements = Vec<(String, Element)>;

fn build(document: &Document, node: &Value, elements: &mut Elements) -> Element {
    let tag = node[0].as_str().unwrap();
    let id = node[1].as_str().unwrap();
    let element = Element::create(document, tag).unwrap();
    element.set_id(id).unwrap();
    elements.push((id.to_owned(), element.clone()));
    for (name, value) in node[2].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for child in node[3].as_array().unwrap() {
        match child.as_str() {
            Some(text) => element.set_text(text).unwrap(),
            // Div has no `datalist`.
            None if child[0] == "datalist" => {}
            None => element
                .append_child(&build(document, child, elements))
                .unwrap(),
        }
    }
    element
}

fn flags(validity: div::Validity) -> Vec<&'static str> {
    [
        (validity.value_missing, "valueMissing"),
        (validity.type_mismatch, "typeMismatch"),
        (validity.too_long, "tooLong"),
        (validity.too_short, "tooShort"),
        (validity.range_underflow, "rangeUnderflow"),
        (validity.range_overflow, "rangeOverflow"),
        (validity.step_mismatch, "stepMismatch"),
        (validity.bad_input, "badInput"),
        (validity.custom_error, "customError"),
    ]
    .into_iter()
    .filter_map(|(set, name)| set.then_some(name))
    .collect()
}

fn replay(scenario: &Value) -> BTreeMap<&'static str, Value> {
    let document = Document::new(800, 600).unwrap();
    let mut elements = Elements::new();
    let tree = json!(["form", "f", scenario["form"], scenario["tree"]]);
    let form = build(&document, &tree, &mut elements);
    document.body().append_child(&form).unwrap();
    document.update_all().unwrap();
    let find = |id: &str| {
        let found = elements.iter().find(|(own, _)| own == id);
        found.expect("an element of the scenario").1.clone()
    };

    let events: Rc<RefCell<Vec<Value>>> = Rc::default();
    for kind in ["invalid", "focus", "submit"] {
        let events = events.clone();
        document
            .body()
            .on_capture(kind, move |event| {
                let id = event.target().unwrap().get_attribute("id").unwrap();
                events.borrow_mut().push(if kind == "invalid" {
                    json!([kind, id, event.bubbles(), event.cancelable()])
                } else {
                    json!([kind, id])
                });
                if kind == "submit" {
                    event.prevent_default();
                }
            })
            .unwrap();
    }

    for step in scenario["steps"].as_array().unwrap() {
        let element = find(step[1].as_str().unwrap());
        let text = step[2].as_str().unwrap_or_default();
        match step[0].as_str().unwrap() {
            "value" => element.set_control_value(text).unwrap(),
            "checked" => element.set_checked(step[2].as_bool().unwrap()).unwrap(),
            "custom" => element.set_custom_validity(text).unwrap(),
            "type" => {
                element.focus().unwrap();
                element.edit_text(EditCommand::SelectAll).unwrap();
                document.dispatch_text_input(text).unwrap();
            }
            "backspace" => {
                element.focus().unwrap();
                let end = element.control_value().unwrap().unwrap().len();
                element.set_selection(end, end).unwrap();
                document
                    .dispatch_key(KeyEventType::Down, Key::Backspace, Modifiers::NONE, false)
                    .unwrap();
            }
            other => panic!("unknown step {other}"),
        }
    }
    document.update_all().unwrap();
    if let Some(focused) = document.focused_element().unwrap() {
        focused.blur().unwrap();
    }
    events.take();

    let submitter = scenario["submitter"].as_str().map(find);
    let mut parts = BTreeMap::new();
    let data = form.form_data(submitter.as_ref()).unwrap();
    let is_file = |name: &str| {
        elements.iter().any(|(_, element)| {
            element.get_attribute("type").unwrap().as_deref() == Some("file")
                && element.get_attribute("name").unwrap().as_deref() == Some(name)
        })
    };
    // The capture records a file by its name.
    let entries: Vec<Value> = data
        .iter()
        .map(|(name, value)| {
            if is_file(name) {
                json!([name, { "file": value }])
            } else {
                json!([name, value])
            }
        })
        .collect();
    parts.insert("entries", json!(entries));
    let mut controls = serde_json::Map::new();
    for (id, element) in &elements {
        let tag = element.local_name().unwrap().unwrap();
        if ["input", "textarea", "select", "button"].contains(&tag.as_str()) {
            controls.insert(
                id.clone(),
                json!({
                    "willValidate": element.will_validate().unwrap(),
                    "flags": flags(element.validity().unwrap()),
                    "message": element.validation_message().unwrap(),
                }),
            );
        }
    }
    parts.insert("controls", controls.into());
    parts.insert("checkValidity", json!(form.check_validity().unwrap()));
    parts.insert("checkEvents", events.take().into());
    match &submitter {
        Some(submitter) => {
            submitter.dispatch_click_event().unwrap();
        }
        None => form.request_submit(None).unwrap(),
    }
    parts.insert("submitEvents", events.take().into());
    let focused = document.focused_element().unwrap();
    parts.insert(
        "focused",
        json!(focused
            .and_then(|focused| focused.get_attribute("id").unwrap())
            .unwrap_or_default()),
    );
    parts
}

#[test]
fn entry_lists_and_validation_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let scenarios = oracle["scenarios"].as_object().unwrap();
    assert!(scenarios.len() > 95, "only {} scenarios", scenarios.len());
    let mut report = String::new();
    let mut differing = Vec::new();
    for (name, entry) in scenarios {
        for (part, actual) in replay(&entry["scenario"]) {
            let expected = &entry["record"][part];
            if actual == *expected {
                continue;
            }
            let key = format!("{name}/{part}");
            let known = KNOWN_DIFFERENCES.iter().find(|known| known.0 == key);
            if known.is_none_or(|known| serde_json::from_str::<Value>(known.1).unwrap() != actual) {
                report += &format!("{key}\n  chromium {expected}\n  div      {actual}\n");
            }
            differing.push(key);
        }
    }
    assert!(report.is_empty(), "{report}");
    for (key, _, _) in KNOWN_DIFFERENCES {
        assert!(
            differing.iter().any(|found| found == key),
            "{key} matches now"
        );
    }
}

#[test]
fn reset_callbacks_follow_the_reset_and_not_a_cancelled_one() {
    let document = Document::new(200, 200).unwrap();
    let form = Element::create(&document, "form").unwrap();
    let input = Element::create(&document, "input").unwrap();
    input.set_attribute("value", "first").unwrap();
    form.append_child(&input).unwrap();
    document.body().append_child(&form).unwrap();
    let seen: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = seen.clone();
    let weak = input.downgrade();
    input
        .on_form_reset(move || {
            let input = weak.upgrade().unwrap();
            sink.borrow_mut()
                .push(input.control_value().unwrap().unwrap());
        })
        .unwrap();
    input.set_control_value("second").unwrap();
    let cancel = form.on("reset", |event| event.prevent_default()).unwrap();
    form.reset().unwrap();
    assert!(seen.borrow().is_empty());
    cancel.remove().unwrap();
    form.reset().unwrap();
    assert_eq!(*seen.borrow(), ["first"]);
}

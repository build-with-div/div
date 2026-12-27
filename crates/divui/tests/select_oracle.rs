//! A drop-down select's keyboard against pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/select-v1/chromium.json` comes from
//! `tools/qualification/capture_select_oracle.py`; Windows and Linux recorded
//! the same. This test plays its steps to Div and compares after each one the
//! chosen option, the events with the value they saw, and the focus.
//!
//! Div doesn't draw a select's open list yet, so a run is played up to the
//! step that opens it. `UNPLAYED` counts the runs that end there.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::StylePreset;
use div::{KeyEventType, Modifiers, PointerInput, PointerInputKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str = include_str!("../../../tests/fidelity/fixtures/select-v1/chromium.json");
/// Where Div differs, as the steps up to there: Chromium's typing finds a
/// letter with an accent by its base letter, for which Div has no table yet.
/// Each must still differ.
const GAPS: &[&str] = &[" e", " e wait:1300 E", " e wait:1300"];
/// The runs that open the list.
const UNPLAYED: usize = 33;

fn key(document: &Document, code: i32, name: &str, text: Option<&str>, modifiers: Modifiers) {
    for (event, text) in [(KeyEventType::Down, text), (KeyEventType::Up, None)] {
        document
            .dispatch_key_input(event, code, Some(name), text, modifiers)
            .unwrap();
    }
}

fn step(document: &Document, field: &Element, step: &str) {
    let (kind, rest) = step.split_once(':').unwrap_or((step, ""));
    let press = |code, name: &str| key(document, code, name, None, Modifiers::NONE);
    match kind {
        "" => {}
        "set" => field.set_control_value(rest).unwrap(),
        "wait" => std::thread::sleep(std::time::Duration::from_millis(rest.parse().unwrap())),
        "blur" => field.blur().unwrap(),
        "focus" => field.focus().unwrap(),
        "press" => {
            document.update_all().unwrap();
            let bounds = field.bounding_rect().unwrap().unwrap();
            let (x, y) = (
                bounds.x + bounds.width / 2.0,
                bounds.y + bounds.height / 2.0,
            );
            for kind in [
                PointerInputKind::Move,
                PointerInputKind::Down,
                PointerInputKind::Up,
            ] {
                document
                    .dispatch_pointer_input(PointerInput::mouse(kind, x, y))
                    .unwrap();
            }
        }
        "Up" => press(38, "ArrowUp"),
        "Down" => press(40, "ArrowDown"),
        "Left" => press(37, "ArrowLeft"),
        "Right" => press(39, "ArrowRight"),
        "Back" => press(8, "Backspace"),
        "Home" => press(36, "Home"),
        "End" => press(35, "End"),
        "PgUp" => press(33, "PageUp"),
        "PgDn" => press(34, "PageDown"),
        "Tab" => press(9, "Tab"),
        "Space" => key(document, 32, " ", Some(" "), Modifiers::NONE),
        text => {
            let code = text.to_ascii_uppercase().chars().next().unwrap() as i32;
            key(document, code, text, Some(text), Modifiers::NONE);
        }
    }
}

/// Options, and groups of them, below `parent`.
fn fill(document: &Document, parent: &Element, options: &Value) {
    for entry in options.as_array().unwrap() {
        let group = entry.get(2);
        let tag = if group.is_some() {
            "optgroup"
        } else {
            "option"
        };
        let element = Element::create(document, tag).unwrap();
        let name = entry[0].as_str().unwrap();
        match group {
            Some(options) => {
                element.set_attribute("label", name).unwrap();
                fill(document, &element, options);
            }
            None => element.set_text(name).unwrap(),
        }
        for attribute in entry[1].as_str().unwrap().split_whitespace() {
            let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            element.set_attribute(name, value).unwrap();
        }
        parent.append_child(&element).unwrap();
    }
}

#[test]
fn a_closed_select_takes_keys_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let (mut different, mut compared, mut unplayed) = (Vec::new(), 0, 0);
    let mut gaps = Vec::new();
    for run in oracle["runs"].as_array().unwrap() {
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let field = Element::create(&document, "select").unwrap();
        field.set_attribute("id", "field").unwrap();
        for name in run["attributes"].as_array().unwrap() {
            field.set_attribute(name.as_str().unwrap(), "").unwrap();
        }
        fill(&document, &field, &run["options"]);
        let after = Element::create(&document, "button").unwrap();
        after.set_attribute("id", "after").unwrap();
        document.body().append_child(&field).unwrap();
        document.body().append_child(&after).unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        for name in ["input", "change"] {
            let (events, target) = (events.clone(), field.clone());
            field
                .on(name, move |_| {
                    let value = target.control_value().unwrap().unwrap();
                    events.borrow_mut().push(json!([name, value]));
                })
                .unwrap();
        }
        document.update_all().unwrap();
        let _ = field.focus();
        let mut played = Vec::new();
        for state in run["states"].as_array().unwrap() {
            if state["open"] == json!(true) {
                unplayed += 1;
                break;
            }
            let name = state["step"].as_str().unwrap();
            step(&document, &field, name);
            played.push(name);
            let index = field
                .selected_index()
                .unwrap()
                .map_or(-1, |index| index as i64);
            let focus = document
                .focused_element()
                .unwrap()
                .and_then(|element| element.get_attribute("id").unwrap());
            let div = json!({"index": index, "events": events.take(), "focus": focus});
            compared += 1;
            for entry in ["index", "events", "focus"] {
                if div[entry] != state[entry] {
                    let steps = played.join(" ");
                    if GAPS.contains(&steps.as_str()) {
                        gaps.push(steps);
                        continue;
                    }
                    different.push(format!(
                        "{} options, {}: {entry}: Chromium {}, Div {}",
                        run["options"].as_array().unwrap().len(),
                        played.join(" "),
                        state[entry],
                        div[entry]
                    ));
                }
            }
        }
    }
    println!("{compared} states compared, {unplayed} runs end at the open list");
    assert!(different.is_empty(), "{}", different.join("\n"));
    assert_eq!(unplayed, UNPLAYED);
    for gap in GAPS {
        assert!(gaps.iter().any(|steps| steps == gap), "{gap} is closed");
    }
}

#[test]
fn options_and_gauges_take_no_focus() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let oracle = &oracle["focus"];
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let mut elements: Vec<(&str, Element)> = Vec::new();
    for entry in oracle["page"].as_array().unwrap() {
        let [tag, id, attributes, parent] =
            [0, 1, 2, 3].map(|index| entry[index].as_str().unwrap());
        let element = Element::create(&document, tag).unwrap();
        element.set_attribute("id", id).unwrap();
        for attribute in attributes.split_whitespace() {
            let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            element.set_attribute(name, value).unwrap();
        }
        match elements.iter().find(|(id, _)| *id == parent) {
            Some((_, parent)) => parent.append_child(&element).unwrap(),
            None => document.body().append_child(&element).unwrap(),
        };
        elements.push((id, element));
    }
    document.update_all().unwrap();
    let focused = || {
        let element = document.focused_element().unwrap();
        element.and_then(|element| element.get_attribute("id").unwrap())
    };
    let mut script = Vec::new();
    for (id, element) in &elements {
        if element.focus().is_ok() && focused().as_deref() == Some(id) {
            script.push(*id);
        }
    }
    assert_eq!(json!(script), oracle["script"]);
    elements[0].1.focus().unwrap();
    let mut tab = vec![focused()];
    while tab.len() < oracle["tab"].as_array().unwrap().len() {
        key(&document, 9, "Tab", None, Modifiers::NONE);
        tab.push(focused());
    }
    assert_eq!(json!(tab), oracle["tab"]);
}

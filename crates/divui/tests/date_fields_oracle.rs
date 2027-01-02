//! Editing of date and time fields against pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/date-fields-v1/chromium-*.json` comes from
//! `tools/qualification/capture_date_fields_oracle.py`. This test plays its
//! steps to Div under the browser preset and compares after each one the parts
//! that are shown, the part that is edited, the value, the events with the
//! value they saw, and the focus.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::StylePreset;
use div::{FontFaceDescriptor, KeyEventType, Modifiers, PointerInput, PointerInputKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str = if cfg!(windows) {
    include_str!("../../../tests/fidelity/fixtures/date-fields-v1/chromium-windows.json")
} else if cfg!(target_os = "macos") {
    include_str!("../../../tests/fidelity/fixtures/date-fields-v1/chromium-macos.json")
} else {
    include_str!("../../../tests/fidelity/fixtures/date-fields-v1/chromium-linux.json")
};

/// Where Div differs: the run's type and attributes, the step's index, the
/// entries and why. Each must still differ.
const GAPS: &[(&str, &str, usize, &[&str], &str)] = &[
    ("date", "value=2026-12-25", 3, &["focus"], NO_STOP),
    ("date", "value=2026-12-25", 4, &["focus", "edited"], NO_STOP),
    ("date", "value=2026-12-25", 1, &["focus"], WRAPS),
    ("date", "required=", 4, &["focus"], NO_STOP),
    ("date", "required=", 5, &["focus", "edited"], NO_STOP),
    (
        "datetime-local",
        "value=2026-12-25T13:45",
        6,
        &["focus"],
        NO_STOP,
    ),
    (
        "datetime-local",
        "value=2026-12-25T13:45",
        7,
        &["focus", "edited"],
        NO_STOP,
    ),
];
const NO_STOP: &str = "the button has no popup yet, so Tab doesn't stop at it";
const WRAPS: &str = "Shift+Tab before the first element goes to the last one, not to the browser";

fn key(document: &Document, code: i32, name: &str, text: Option<&str>, modifiers: Modifiers) {
    for (event, text) in [(KeyEventType::Down, text), (KeyEventType::Up, None)] {
        document
            .dispatch_key_input(event, code, Some(name), text, modifiers)
            .unwrap();
    }
}

fn step(document: &Document, field: &Element, state: &Value) {
    let step = state["step"].as_str().unwrap();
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
            let at = |index: usize| state["at"][index].as_f64().unwrap() as f32;
            let (x, y) = (bounds.x + at(0), bounds.y + at(1));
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
        "Del" => press(46, "Delete"),
        "Home" => press(36, "Home"),
        "End" => press(35, "End"),
        "PgUp" => press(33, "PageUp"),
        "PgDn" => press(34, "PageDown"),
        "Tab" => press(9, "Tab"),
        "ShiftTab" => key(document, 9, "Tab", None, Modifiers::SHIFT),
        text => {
            let code = text.to_ascii_uppercase().chars().next().unwrap() as i32;
            key(document, code, text, Some(text), Modifiers::NONE);
        }
    }
}

/// Noon on 25 December of the year the recording was made in: an empty year
/// starts from the current one.
fn recorded_time() -> i64 {
    1_798_200_000
}

#[test]
fn date_fields_are_edited_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["year"], 2026, "`recorded_time` is in another year");
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../div-text/fonts/DejaVuSans.ttf"
    );
    let font = std::fs::read(font).unwrap();
    let mut different = Vec::new();
    let mut used = vec![false; GAPS.len()];
    let mut compared = 0;
    for run in oracle["runs"].as_array().unwrap() {
        let document = Document::new(800, 600).unwrap();
        document.set_local_time(recorded_time).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document
            .register_font_face(font.clone(), FontFaceDescriptor::new("Probe"))
            .unwrap();
        let field = Element::create(&document, "input").unwrap();
        let kind = run["type"].as_str().unwrap();
        field.set_attribute("type", kind).unwrap();
        field.set_attribute("id", "field").unwrap();
        let mut attributes = Vec::new();
        for (name, value) in run["attributes"].as_object().unwrap() {
            let value = value.as_str().unwrap();
            field.set_attribute(name, value).unwrap();
            attributes.push(format!("{name}={value}"));
        }
        let attributes = attributes.join(" ");
        field.set_attribute("style", "font-family: Probe").unwrap();
        let after = Element::create(&document, "button").unwrap();
        after.set_attribute("id", "after").unwrap();
        document.body().append_child(&field).unwrap();
        document.body().append_child(&after).unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        for name in ["input", "change"] {
            let (events, target) = (events.clone(), field.clone());
            field
                .on(name, move |_| {
                    let value = target.control_value().unwrap();
                    events.borrow_mut().push(json!([name, value]));
                })
                .unwrap();
        }
        document.update_all().unwrap();
        let states = run["states"].as_array().unwrap();
        if !states.get(1).is_some_and(|state| {
            let step = state["step"].as_str().unwrap();
            step.starts_with("press:")
        }) {
            // A field that is disabled doesn't take the focus.
            let _ = field.focus();
        }
        for (index, state) in states.iter().enumerate() {
            step(&document, &field, state);
            let (parts, edited) = document.date_field_parts(&field).unwrap();
            let focus = document
                .focused_element()
                .unwrap()
                .and_then(|focused| focused.get_attribute("id").unwrap());
            let found = json!({
                "parts": parts,
                "edited": edited,
                "value": field.control_value().unwrap(),
                "events": events.take(),
                "focus": focus,
            });
            for (name, found) in found.as_object().unwrap() {
                compared += 1;
                let name = name.as_str();
                let step = state["step"].as_str().unwrap();
                let same = *found == state[name];
                let gap = GAPS.iter().position(|gap| {
                    gap.0 == kind && gap.1 == attributes && gap.2 == index && gap.3.contains(&name)
                });
                match gap {
                    Some(gap) if !same => used[gap] = true,
                    _ if !same => different.push(format!(
                        "{kind} [{attributes}] {index} {step:?} {name}: Chromium {}, Div {found}",
                        state[name]
                    )),
                    _ => {}
                }
            }
        }
    }
    for (gap, used) in GAPS.iter().zip(used) {
        if !used {
            different.push(format!("the gap {gap:?} is closed: remove it"));
        }
    }
    assert!(
        different.is_empty(),
        "{} of {compared} differ:\n{}",
        different.len(),
        different.join("\n")
    );
}

/// An empty year starts from the year on the computer's own clock. UTC's is
/// another one for hours around New Year.
#[test]
fn an_empty_year_is_the_one_on_the_local_clock() {
    const NEW_YEAR: i64 = 1_798_761_600;
    for (clock, year) in [
        ((|| NEW_YEAR - 1) as fn() -> i64, "2026"),
        (|| NEW_YEAR, "2027"),
    ] {
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document.set_local_time(clock).unwrap();
        let field = Element::create(&document, "input").unwrap();
        field.set_attribute("type", "date").unwrap();
        document.body().append_child(&field).unwrap();
        document.update_all().unwrap();
        field.focus().unwrap();
        for (code, name) in [(39, "ArrowRight"), (39, "ArrowRight"), (38, "ArrowUp")] {
            key(&document, code, name, None, Modifiers::NONE);
        }
        let (parts, _) = document.date_field_parts(&field).unwrap();
        assert_eq!(parts.last().unwrap(), year);
    }
}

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

// The engine seeds an empty year from the UTC clock. The recording stores
// the capture year. Only arrow steps that started with a blank year depend
// on it. In particular, never move literal dates, typed years or limits.
fn utc_year(mut days: u64) -> i64 {
    let mut year = 1970;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let length = if leap { 366 } else { 365 };
        if days < length {
            return year;
        }
        days -= length;
        year += 1;
    }
}

fn recording_for_year(recording: &str, year: i64) -> Value {
    let mut oracle: Value = serde_json::from_str(recording).unwrap();
    let captured = oracle["year"].as_i64().unwrap();
    // Run, control, step, key and offset from the initial year. Check the
    // pinned values before translating the year in the expected result.
    for (run, kind, index, key, offset) in [
        (15, "date", 4, "Up", 0),
        (16, "date", 4, "Down", 0),
        (16, "date", 5, "Down", -1),
        (27, "month", 3, "Up", 0),
        (29, "week", 3, "Up", 0),
        (105, "month", 2, "Down", 0),
        (105, "month", 3, "Up", 1),
    ] {
        let case = &mut oracle["runs"][run];
        assert_eq!(case["type"], kind);
        let state = &mut case["states"][index];
        assert_eq!(state["step"], key);
        let part = state["edited"].as_u64().unwrap() as usize;
        assert_eq!(state["parts"][part], (captured + offset).to_string());
        state["parts"][part] = json!((year + offset).to_string());
        let suffix = match run {
            27 => "-01",
            29 => "-W01",
            _ => continue,
        };
        for value in ["/value", "/events/0/1", "/events/1/1"] {
            let recorded = state.pointer_mut(value).unwrap();
            assert_eq!(*recorded, format!("{captured}{suffix}"));
            *recorded = json!(format!("{year}{suffix}"));
        }
    }
    oracle
}

#[test]
fn only_the_calendar_seed_moves_at_the_utc_year_boundary() {
    assert_eq!(utc_year(20_818), 2026);
    assert_eq!(utc_year(20_819), 2027);
    for recording in [
        include_str!("../../../tests/fidelity/fixtures/date-fields-v1/chromium-windows.json"),
        include_str!("../../../tests/fidelity/fixtures/date-fields-v1/chromium-linux.json"),
    ] {
        let original: Value = serde_json::from_str(recording).unwrap();
        assert_eq!(recording_for_year(recording, 2026), original);
        let shifted = recording_for_year(recording, 2027);
        let mut changes = 0;
        for (run, before) in original["runs"].as_array().unwrap().iter().enumerate() {
            for (index, state) in before["states"].as_array().unwrap().iter().enumerate() {
                for (key, field) in state.as_object().unwrap() {
                    if *field != shifted["runs"][run]["states"][index][key] {
                        changes += 1;
                    }
                }
            }
        }
        assert_eq!(changes, 11);
        assert_eq!(shifted["runs"][16]["states"][5]["parts"][4], "2026");
        assert_eq!(shifted["runs"][29]["states"][3]["events"][1][1], "2027-W01");
        assert_eq!(shifted["runs"][105]["states"][3]["parts"][2], "2028");
    }
}

#[test]
fn date_fields_are_edited_as_in_chromium() {
    let days = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() / 86_400;
    let oracle = recording_for_year(ORACLE, utc_year(days));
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

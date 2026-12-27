//! Typing, deleting, undo, the clipboard, input methods, `maxlength` and Tab
//! focus in text controls against pinned Chromium 147.
//!
//! `tools/qualification/capture_text_entry_oracle.py` recorded every step of
//! each scenario: the value, the selection in UTF-16 units, the clipboard and
//! the events with their type, input type, data and the value at that moment.
//! This replays the same steps through `Document`'s public input methods.
//! [`GAPS`] lists what differs and must keep differing until it is fixed.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-entry-v1/chromium-linux.json");

/// Scenarios that differ from Chromium, with what differs.
const GAPS: &[(&str, &str)] = &[
    (
        "compose_lines_text",
        "a preview with a line break reports each line as an `input` of its own",
    ),
    (
        "max_compose_cancel_text",
        "`beforeinput` of an emptied preview comes after the preview is gone",
    ),
    ("max_compose_cancel_textarea", "as max_compose_cancel_text"),
    (
        "undo_compose_cancel",
        "as max_compose_cancel_text, and undo selects one character less",
    ),
    (
        "commit_blur_in_compositionupdate",
        "`change` of a field blurred in a commit's `compositionupdate` comes before `beforeinput`",
    ),
    (
        "undo_value_redo",
        "redo after a program set the value appends the redone text",
    ),
];

fn utf16(text: &str, offset: usize) -> usize {
    text[..offset].encode_utf16().count()
}

fn utf8(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (at, character) in text.char_indices() {
        if seen >= units {
            return at;
        }
        seen += character.len_utf16();
    }
    text.len()
}

struct Field {
    document: Document,
    element: Element,
    events: Rc<RefCell<Vec<Value>>>,
    composing: Rc<Cell<bool>>,
}

impl Field {
    fn new(control: &Value) -> Self {
        let document = Document::new(400, 200).unwrap();
        let body = document.body();
        let button = Element::create(&document, "button").unwrap();
        body.append_child(&button).unwrap();
        let element = Element::create(&document, control["tag"].as_str().unwrap()).unwrap();
        for (name, value) in control["attributes"].as_object().unwrap() {
            element
                .set_attribute(name, value.as_str().unwrap())
                .unwrap();
        }
        let markup = control["markup"].as_str();
        if let Some(text) = markup.filter(|text| !text.is_empty()) {
            element.append_text_node(text).unwrap();
        }
        body.append_child(&element).unwrap();
        if markup.is_none() {
            element
                .set_control_value(control["value"].as_str().unwrap())
                .unwrap();
        }
        let events = Rc::new(RefCell::new(Vec::new()));
        let composing = Rc::new(Cell::new(false));
        for name in [
            "beforeinput",
            "input",
            "change",
            "compositionstart",
            "compositionupdate",
            "compositionend",
        ] {
            let events = events.clone();
            let target = element.clone();
            let composing = composing.clone();
            element
                .on(name, move |event| {
                    let info = event.input_info();
                    match name {
                        "compositionstart" => composing.set(true),
                        "compositionend" => composing.set(false),
                        _ => {}
                    }
                    let data = if name.starts_with("composition") {
                        json!(event.key_text)
                    } else {
                        json!(info.and_then(|info| info.data().map(str::to_owned)))
                    };
                    events.borrow_mut().push(json!([
                        name,
                        info.map(|info| info.input_type().as_str()),
                        data,
                        target.control_value().unwrap().unwrap(),
                    ]));
                })
                .unwrap();
        }
        document.set_clipboard_text("kept").unwrap();
        if markup.is_some() {
            button.focus().unwrap();
        } else {
            element.focus().unwrap();
            let end = element.control_value().unwrap().unwrap().len();
            if element.selection().unwrap() != Some((end, end)) {
                element.set_selection(end, end).unwrap();
            }
        }
        events.borrow_mut().clear();
        Self {
            document,
            element,
            events,
            composing,
        }
    }

    fn key(&self, code: i32, key: &str, text: Option<&str>, modifiers: Modifiers) {
        self.document
            .dispatch_key_input(KeyEventType::Down, code, Some(key), text, modifiers)
            .unwrap();
        self.document
            .dispatch_key_input(KeyEventType::Up, code, Some(key), None, modifiers)
            .unwrap();
    }

    fn press(&self, name: &str) {
        let mut modifiers = Modifiers::NONE;
        let mut key = name;
        while let Some((held, rest)) = key.split_once('+') {
            modifiers = modifiers
                | match held {
                    "Ctrl" => Modifiers::CTRL,
                    "Shift" => Modifiers::SHIFT,
                    other => panic!("modifier {other}"),
                };
            key = rest;
        }
        let code = match key {
            "Backspace" => 8,
            "Tab" => 9,
            "Enter" => 13,
            "End" => 35,
            "Home" => 36,
            "ArrowLeft" => 37,
            "ArrowRight" => 39,
            "Insert" => 45,
            "Delete" => 46,
            letter => i32::from(letter.to_ascii_uppercase().as_bytes()[0]),
        };
        self.key(code, key, (key == "Enter").then_some("\r"), modifiers);
    }

    fn listen(&self, name: &str) {
        let document = self.document.clone();
        if let Some(event_type) = name.strip_prefix("blur-in-") {
            let field = self.element.clone();
            self.element
                .on(event_type, move |_| field.blur().unwrap())
                .unwrap();
            return;
        }
        let (event_type, writes, cancels) = match name {
            "cancel-keydown" => ("keydown", false, true),
            "write-and-cancel-keydown" => ("keydown", true, true),
            "write-in-keydown" => ("keydown", true, false),
            "write-in-input" => ("input", true, false),
            "cancel-beforeinput" => ("beforeinput", false, true),
            "cancel-compositionstart" => ("compositionstart", false, true),
            "cancel-compositionupdate" => ("compositionupdate", false, true),
            other => panic!("listener {other}"),
        };
        self.element
            .on(event_type, move |event| {
                if writes {
                    document.set_clipboard_text("from app").unwrap();
                }
                if cancels {
                    event.prevent_default();
                }
            })
            .unwrap();
    }

    fn apply(&self, step: &Value) {
        let text = || step[1].as_str().unwrap();
        match step[0].as_str().unwrap() {
            "clipboard" => self.document.set_clipboard_text(text()).unwrap(),
            "value" => self.element.set_control_value(text()).unwrap(),
            "select" => {
                let value = self.element.control_value().unwrap().unwrap();
                let at = |index: usize| utf8(&value, step[index].as_u64().unwrap() as usize);
                self.element
                    .set_selection_range(at(1), at(2), SelectionDirection::None)
                    .unwrap();
            }
            "attr" => match step[2].as_str() {
                Some(value) => self.element.set_attribute(text(), value).unwrap(),
                None => drop(self.element.remove_attribute(text()).unwrap()),
            },
            "key" => self.press(text()),
            "type" => {
                for character in text().chars() {
                    let character = character.to_string();
                    self.key(0, &character, Some(&character), Modifiers::NONE);
                }
            }
            "compose" => {
                if !self.composing() {
                    self.document.dispatch_composition_start().unwrap();
                }
                self.document.dispatch_composition_update(text()).unwrap();
                if text().is_empty() {
                    self.document.dispatch_composition_end("").unwrap();
                }
            }
            "commit" if self.composing() => {
                self.document.dispatch_composition_end(text()).unwrap();
            }
            "commit" => self.document.dispatch_text_input(text()).unwrap(),
            "blur" => self.element.blur().unwrap(),
            "focus" => self.element.focus().unwrap(),
            "listen" => self.listen(text()),
            other => panic!("step {other}"),
        }
    }

    fn composing(&self) -> bool {
        self.composing.get()
    }

    fn record(&self, selects: bool) -> Value {
        let value = self.element.control_value().unwrap().unwrap();
        let selection = self
            .element
            .selection()
            .unwrap()
            .filter(|_| selects)
            .map(|(start, end)| [utf16(&value, start), utf16(&value, end)]);
        json!({
            "value": value,
            "selection": selection,
            "clipboard": self.document.clipboard_text().unwrap(),
            "events": self.events.take(),
        })
    }
}

/// The steps that differ, as messages.
fn replay(scenario: &Value) -> Vec<String> {
    let field = Field::new(&scenario["control"]);
    let mut differences = Vec::new();
    let steps = scenario["steps"].as_array().unwrap();
    let records = scenario["records"].as_array().unwrap();
    assert_eq!(steps.len(), records.len());
    for (step, expected) in steps.iter().zip(records) {
        field.apply(step);
        // The types without a selection API in the browser record none.
        let actual = field.record(!expected["selection"].is_null());
        if actual != *expected {
            differences.push(format!(
                "{step}\n    Chromium {expected}\n    Div      {actual}"
            ));
        }
    }
    differences
}

#[test]
fn text_entry_matches_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let only = std::env::var("DIV_TEXT_SCENARIO").ok();
    let mut failures = Vec::new();
    let mut matching = 0;
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let differences = replay(scenario);
        let gap = GAPS.iter().find(|(gap, _)| gap == name);
        match (differences.is_empty(), gap) {
            (true, None) => matching += 1,
            (false, Some(_)) => {}
            (true, Some((_, reason))) => {
                failures.push(format!("{name} matches now, so its gap can go: {reason}"));
            }
            (false, None) => failures.push(format!("{name}:\n  {}", differences.join("\n  "))),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} scenarios differ\n{}",
        failures.len(),
        failures.len() + matching,
        failures.join("\n")
    );
    assert!(
        only.is_some() || matching > 250,
        "only {matching} scenarios ran"
    );
}

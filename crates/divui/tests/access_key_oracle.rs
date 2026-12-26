//! `accesskey` against pinned Windows Chromium 147:
//! `tests/fidelity/fixtures/access-key-v1/chromium-windows.json`, which
//! `tools/qualification/capture_access_key_oracle.py` records. Each
//! scenario presses Alt (and Shift) with a letter on the capture's page, and
//! the events and the state after must match. The `details` element's
//! `toggle` comes from the queue, so the test runs a frame before reading.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element, Key, KeyEventType, Modifiers};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/access-key-v1/chromium-windows.json");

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

struct Page {
    document: Document,
    log: Rc<RefCell<Vec<Value>>>,
    cancel_keydown: Rc<RefCell<bool>>,
}

impl Page {
    fn new() -> Self {
        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        let add = |parent: &Element, tag: &str, attributes: &[(&str, &str)], text: &str| {
            let element = Element::create(&document, tag).unwrap();
            for (name, value) in attributes {
                element.set_attribute(name, value).unwrap();
            }
            if !text.is_empty() {
                element.set_text(text).unwrap();
            }
            parent.append_child(&element).unwrap();
            element
        };
        add(
            &body,
            "button",
            &[("id", "button"), ("accesskey", "b")],
            "button",
        );
        add(
            &body,
            "a",
            &[("id", "link"), ("href", "#x"), ("accesskey", "l")],
            "link",
        );
        add(
            &body,
            "input",
            &[("id", "field"), ("accesskey", "f"), ("value", "text")],
            "",
        );
        add(
            &body,
            "input",
            &[("id", "check"), ("type", "checkbox"), ("accesskey", "c")],
            "",
        );
        add(
            &body,
            "label",
            &[("id", "label"), ("for", "labelled"), ("accesskey", "m")],
            "label",
        );
        add(&body, "input", &[("id", "labelled")], "");
        let details = add(&body, "details", &[("id", "details")], "");
        add(
            &details,
            "summary",
            &[("id", "summary"), ("accesskey", "s")],
            "summary",
        );
        add(
            &body,
            "div",
            &[("id", "div"), ("tabindex", "0"), ("accesskey", "d")],
            "div",
        );
        add(
            &body,
            "span",
            &[("id", "plain"), ("accesskey", "p")],
            "plain",
        );
        add(
            &body,
            "button",
            &[("id", "disabled"), ("disabled", ""), ("accesskey", "x")],
            "disabled",
        );
        add(
            &body,
            "button",
            &[("id", "first"), ("accesskey", "t")],
            "first",
        );
        add(
            &body,
            "button",
            &[("id", "second"), ("accesskey", "t")],
            "second",
        );
        add(
            &body,
            "button",
            &[("id", "upper"), ("accesskey", "U")],
            "upper",
        );
        let log: Rc<RefCell<Vec<Value>>> = Rc::default();
        let cancel_keydown: Rc<RefCell<bool>> = Rc::default();
        for kind in [
            "keydown",
            "keyup",
            "keypress",
            "click",
            "focus",
            "blur",
            "change",
            "input",
            "mousedown",
            "mouseup",
            "toggle",
        ] {
            let log = log.clone();
            let cancel = cancel_keydown.clone();
            document
                .on_capture(kind, move |event| {
                    let key = event.key_text.clone();
                    if kind == "keydown" && *cancel.borrow() && key != "Alt" {
                        event.prevent_default();
                    }
                    let mut entry = vec![json!(kind), name_of(event.target())];
                    if kind == "click" {
                        let info = event.mouse_info();
                        entry.extend([
                            json!(info.map_or(0, |info| info.detail)),
                            json!(event.mouse_x as i64),
                            json!(event.mouse_y as i64),
                            json!(true),
                        ]);
                    }
                    if kind.starts_with("key") {
                        let alt = event.modifiers as u32 & Modifiers::ALT.bits() != 0;
                        entry.extend([json!(key), json!(alt)]);
                    }
                    log.borrow_mut().push(Value::Array(entry));
                })
                .unwrap();
        }
        document.update_all().unwrap();
        Page {
            document,
            log,
            cancel_keydown,
        }
    }

    fn state(&self) -> Value {
        let by_id = |id: &str| self.document.element_by_id(id).unwrap().unwrap();
        let focused = self.document.focused_element().unwrap();
        json!({
            "focused": focused.clone().map_or(json!("BODY"), |element| name_of(Some(element))),
            "checked": by_id("check").is_checked().unwrap(),
            "open": by_id("details").get_attribute("open").unwrap().is_some(),
        })
    }
}

#[test]
fn access_keys_match_windows_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let page = Page::new();
        *page.cancel_keydown.borrow_mut() = scenario["cancel_keydown"].as_bool().unwrap();
        let letter = scenario["letter"].as_str().unwrap().chars().next().unwrap();
        let shift = scenario["shift"].as_bool().unwrap();
        let held = if shift {
            Modifiers::ALT | Modifiers::SHIFT
        } else {
            Modifiers::ALT
        };
        let shown = if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        };
        let document = &page.document;
        let raw = |kind, code, text, modifiers| {
            document
                .dispatch_key_event(kind, code, Some(text), modifiers)
                .unwrap()
        };
        for _ in 0..scenario["presses"].as_u64().unwrap() {
            raw(KeyEventType::Down, 18, "Alt", Modifiers::ALT);
            if shift {
                raw(KeyEventType::Down, 16, "Shift", held);
            }
            document
                .dispatch_key(KeyEventType::Down, Key::Char(shown), held, false)
                .unwrap();
            document
                .dispatch_key(KeyEventType::Up, Key::Char(shown), held, false)
                .unwrap();
            if shift {
                raw(KeyEventType::Up, 16, "Shift", Modifiers::ALT);
            }
            raw(KeyEventType::Up, 18, "Alt", Modifiers::NONE);
            document.update_all().unwrap();
            document.dispatch_pending_events().unwrap();
        }
        let log = json!(std::mem::take(&mut *page.log.borrow_mut()));
        let expected_log: Vec<Value> = scenario["log"]
            .as_array()
            .unwrap()
            .iter()
            .cloned()
            .collect();
        let expected_state = json!({
            "focused": scenario["state"]["focused"],
            "checked": scenario["state"]["checked"],
            "open": scenario["state"]["open"],
        });
        let actual = json!({"log": log, "state": page.state()});
        let expected = json!({"log": expected_log, "state": expected_state});
        if actual != expected {
            failures.push(format!("{name}:\n  div    {actual}\n  chrome {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

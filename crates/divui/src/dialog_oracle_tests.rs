//! The `<dialog>` API and events against pinned Chromium 147 (RFC 0015 PR
//! 5), from `tests/fidelity/fixtures/dialog-v1/chromium-linux-x11.json`.
//!
//! The scenarios in [`API`] are replayed through `divui` with every step:
//! the input events and the `beforetoggle`, `toggle`, `cancel` and `close`
//! events in order, with their targets and fields, any error a call
//! returned, the focused element and each dialog's state. The events
//! dispatched while the input is handled are compared with the capture's
//! `events`, and those of the two frames that follow with its `later`.
//!
//! The scenarios `div-engine`'s own replay covers (`ENGINE` here) are
//! replayed too, and only their toggle-family events are compared: their
//! input events, focus and states are that test's.
//!
//! This test lives in the crate because it reads whether a dialog is modal
//! from the engine; `divui` has no public `:modal` query.

use crate::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const LINUX: &str =
    include_str!("../../../tests/fidelity/fixtures/dialog-v1/chromium-linux-x11.json");

/// Replayed here with every step.
const API: &[&str] = &[
    "escape_closes",
    "escape_cancel_prevented",
    "escape_cancel_prevented_activation",
    "escape_keydown_prevented",
    "escape_in_field",
    "escape_non_modal",
    "return_value",
    "request_close_prevented",
    "invalid_state",
    "beforetoggle_prevented",
];

/// Replayed by `div-engine/tests/dialog_oracle.rs`; their toggle-family
/// events are compared here.
const ENGINE: &[&str] = &[
    "modal_open_close",
    "modal_tab",
    "click_dialog_content",
    "script_focus_inert",
    "autofocus",
    "no_focusable",
    "non_modal_focus",
    "non_modal_focus_outside",
    "non_modal_click_outside",
    "remove_open_modal",
    "remove_open_attribute",
    "move_dialog_append",
    "move_dialog_insert_before",
    "move_ancestor_append",
    "move_ancestor_insert_before",
];

/// Not replayed: a press on inert content reaches the modal dialog through
/// its `::backdrop` (RFC 0015 PR 4).
const BACKDROP: &[&str] = &["click_inert", "nested"];

const INPUT_EVENTS: &[&str] = &["mousedown", "mouseup", "click", "keydown", "keyup"];
const TOGGLE_EVENTS: &[&str] = &["beforetoggle", "toggle", "cancel", "close"];

/// The oracle page's controls.
const CONTROL: &str = "padding: 0; border: 1px solid #888888";

struct Page {
    document: Document,
    body: Element,
    by_name: BTreeMap<String, Element>,
    dialogs: Vec<String>,
    log: Rc<RefCell<Vec<Value>>>,
    time_ms: f64,
}

fn name_of(element: Option<Element>) -> String {
    element
        .and_then(|element| element.get_attribute("id").unwrap())
        .unwrap_or_else(|| "none".to_owned())
}

impl Page {
    fn new(oracle: &Value) -> Self {
        let viewport = oracle["viewport"].as_array().unwrap();
        let document = Document::new(
            viewport[0].as_u64().unwrap() as i32,
            viewport[1].as_u64().unwrap() as i32,
        )
        .unwrap();
        // divui's root, which `Document::body` returns, is the page's
        // `body`; divui creates no `html` or `body` element.
        let body = document.body();
        let mut page = Page {
            document,
            body: body.clone(),
            by_name: BTreeMap::new(),
            dialogs: Vec::new(),
            log: Rc::default(),
            time_ms: 0.0,
        };
        page.name(&body, "body");
        body.set_attribute("style", "margin: 0; padding: 0")
            .unwrap();
        // Every compared event passes the root in its capture phase.
        for kind in INPUT_EVENTS.iter().chain(TOGGLE_EVENTS) {
            let log = page.log.clone();
            body.on_capture(kind, move |event| log.borrow_mut().push(record(event)))
                .unwrap();
        }
        for spec in oracle["outside"].as_array().unwrap() {
            page.placed(spec);
        }
        for dialog in oracle["dialogs"].as_array().unwrap() {
            let name = dialog[0].as_str().unwrap();
            let node = Element::create(&page.document, "dialog").unwrap();
            page.body.append_child(&node).unwrap();
            page.name(&node, name);
            node.set_attribute("style", "font-size: 12px").unwrap();
            page.dialogs.push(name.to_owned());
            let row = Element::create(&page.document, "div").unwrap();
            node.append_child(&row).unwrap();
            row.set_attribute("style", "display: flex").unwrap();
            for child in dialog[1].as_array().unwrap() {
                page.dialog_child(&row, child);
            }
        }
        for spec in oracle["trailing"].as_array().unwrap() {
            page.placed(spec);
        }
        page.frame();
        page.log.borrow_mut().clear();
        page
    }

    fn name(&mut self, element: &Element, name: &str) {
        element.set_attribute("id", name).unwrap();
        self.by_name.insert(name.to_owned(), element.clone());
    }

    fn node(&self, name: &str) -> Element {
        self.by_name[name].clone()
    }

    /// The oracle's `.abs` boxes: `[id, tag, left, top, width, height]`.
    fn placed(&mut self, spec: &Value) {
        let node = Element::create(&self.document, spec[1].as_str().unwrap()).unwrap();
        self.body.append_child(&node).unwrap();
        self.name(&node, spec[0].as_str().unwrap());
        let control = if spec[1] == "div" { "" } else { CONTROL };
        node.set_attribute(
            "style",
            &format!(
                "position: absolute; box-sizing: border-box; margin: 0; left: {}px; \
                 top: {}px; width: {}px; height: {}px; {control}",
                spec[2], spec[3], spec[4], spec[5]
            ),
        )
        .unwrap();
    }

    /// A dialog's `.row` child: `[id, tag, width, height, extra]`.
    fn dialog_child(&mut self, row: &Element, spec: &Value) {
        let tag = spec[1].as_str().unwrap();
        let node = Element::create(&self.document, tag).unwrap();
        row.append_child(&node).unwrap();
        self.name(&node, spec[0].as_str().unwrap());
        let control = if matches!(tag, "button" | "input") {
            CONTROL
        } else {
            ""
        };
        node.set_attribute(
            "style",
            &format!(
                "flex-grow: 0; flex-shrink: 0; box-sizing: border-box; margin: 0; \
                 width: {}px; height: {}px; {control}",
                spec[2], spec[3]
            ),
        )
        .unwrap();
        if spec[4].as_str().unwrap().contains("autofocus") {
            node.set_attribute("autofocus", "").unwrap();
        }
    }

    /// One rendered frame, as the capture waits for.
    fn frame(&mut self) {
        self.time_ms += 16.0;
        self.document.begin_frame(self.time_ms).unwrap();
    }

    fn click(&self, x: f32, y: f32) {
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            self.document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
    }

    fn key(&self, key: &str, shift: bool) {
        let key = match key {
            "Escape" => Key::Escape,
            "Tab" => Key::Tab,
            // The capture names a letter key by its X keysym, `A`; without
            // Shift it types `a`.
            text => {
                let mut chars = text.chars();
                let character = chars.next().unwrap();
                assert!(chars.next().is_none(), "the oracle presses {text}");
                Key::Char(if shift {
                    character
                } else {
                    character.to_ascii_lowercase()
                })
            }
        };
        let modifiers = if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        };
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key(kind, key.clone(), modifiers, false)
                .unwrap();
        }
    }

    /// A script action; an error it returns is logged as the page logs a
    /// thrown exception.
    fn act(&mut self, action: &str) {
        let d1 = self.node("d1");
        let result = match action {
            "show-d1" => d1.show(),
            "close-d1" => d1.close(None),
            "close-d1-ok" => d1.close(Some("ok")),
            "request-close-d1" => d1.request_close(None),
            "request-close-d1-rc" => d1.request_close(Some("rc")),
            "prevent-cancel-d1" => d1.on("cancel", |event| event.prevent_default()).map(drop),
            "prevent-beforetoggle-d1" => d1
                .on("beforetoggle", |event| event.prevent_default())
                .map(drop),
            "prevent-escape-keydown" => self
                .node("body")
                .on("keydown", |event| {
                    if event.key_text == "Escape" {
                        event.prevent_default();
                    }
                })
                .map(drop),
            "remove-open-d1" => d1.remove_attribute("open").map(drop),
            // The oracle lists only the dialogs in the document.
            "remove-d1" => {
                self.dialogs.retain(|name| name != "d1");
                d1.detach()
            }
            "detached-show-modal-d2" => {
                self.dialogs.retain(|name| name != "d2");
                let d2 = self.node("d2");
                d2.detach().unwrap();
                d2.show_modal()
            }
            // `focus()` on an element that cannot take focus does nothing.
            "focus-outside" => match self.node("outside").focus() {
                Err(Error::Engine(div_engine::EngineError::NotFocusable)) => Ok(()),
                result => result,
            },
            "wrap-d1" => {
                let holder = Element::create(&self.document, "div").unwrap();
                self.body.insert_before(&holder, &d1).unwrap();
                self.name(&holder, "holder");
                holder.append_child(&d1)
            }
            "append-d1" => self.body.append_child(&d1),
            "insert-d1" => self.body.insert_before(&d1, &self.node("after")),
            "append-holder" => self.body.append_child(&self.node("holder")),
            "insert-holder" => self
                .body
                .insert_before(&self.node("holder"), &self.node("after")),
            other => {
                let dialog = other
                    .strip_prefix("show-modal-")
                    .unwrap_or_else(|| panic!("action {other} is not replayed"));
                self.node(dialog).show_modal()
            }
        };
        match result {
            Ok(()) => {}
            Err(Error::InvalidState(_)) => self
                .log
                .borrow_mut()
                .push(json!({"type": "exception", "name": "InvalidStateError"})),
            Err(error) => panic!("{action}: {error}"),
        }
    }

    fn take_log(&self) -> Vec<Value> {
        std::mem::take(&mut *self.log.borrow_mut())
    }

    /// `document.activeElement`: the focused element, else `body`.
    fn active(&self) -> String {
        self.document
            .focused_element()
            .unwrap()
            .map_or_else(|| "body".to_owned(), |element| name_of(Some(element)))
    }

    fn dialogs(&self) -> Value {
        let mut dialogs = serde_json::Map::new();
        for name in &self.dialogs {
            let dialog = self.node(name);
            let modal = self
                .document
                .with_engine(|engine| engine.is_modal_dialog(dialog.handle))
                .unwrap()
                .unwrap();
            dialogs.insert(
                name.clone(),
                json!({
                    "open": dialog.get_attribute("open").unwrap().is_some(),
                    "modal": modal,
                    "returnValue": dialog.return_value().unwrap(),
                }),
            );
        }
        Value::Object(dialogs)
    }
}

/// An event as the capture records it.
fn record(event: &Event) -> Value {
    let target = event.target();
    let name = name_of(target.clone());
    match event.event_type.as_str() {
        "keydown" | "keyup" => json!({
            "type": event.event_type,
            "target": name,
            "key": event.key_text,
            "shift": event.modifiers & Modifiers::SHIFT.bits() as i32 != 0,
        }),
        "beforetoggle" => json!({
            "type": "beforetoggle",
            "target": name,
            "cancelable": event.cancelable(),
            "oldState": event.old_state,
            "newState": event.new_state,
        }),
        "toggle" => json!({
            "type": "toggle",
            "target": name,
            "oldState": event.old_state,
            "newState": event.new_state,
        }),
        "cancel" => json!({"type": "cancel", "target": name, "cancelable": event.cancelable()}),
        "close" => json!({
            "type": "close",
            "target": name,
            "returnValue": target.unwrap().return_value().unwrap(),
        }),
        kind => json!({"type": kind, "target": name}),
    }
}

fn toggle_events(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|event| TOGGLE_EVENTS.contains(&event["type"].as_str().unwrap()))
        .cloned()
        .collect()
}

fn oracle() -> Value {
    serde_json::from_str(LINUX).expect("the dialog oracle is JSON")
}

#[test]
fn the_dialog_api_and_events_match_chromium() {
    let oracle = oracle();
    let mut failures = Vec::new();
    for name in API.iter().chain(ENGINE) {
        let full = API.contains(name);
        let mut page = Page::new(&oracle);
        for (index, step) in oracle["scenarios"][name]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let input = step["input"].as_array().unwrap();
            match input[0].as_str().unwrap() {
                "click" => page.click(
                    input[2].as_f64().unwrap() as f32,
                    input[3].as_f64().unwrap() as f32,
                ),
                "key" => page.key(input[1].as_str().unwrap(), input[2] == "s"),
                "do" => page.act(input[1].as_str().unwrap()),
                other => panic!("{name}: unknown input {other}"),
            }
            let events = page.take_log();
            page.frame();
            page.frame();
            let later = page.take_log();
            let wanted_events: Vec<Value> = step["events"].as_array().unwrap().clone();
            let wanted_later: Vec<Value> = step["later"].as_array().unwrap().clone();
            let (actual, wanted) = if full {
                (
                    json!({
                        "events": events,
                        "later": later,
                        "active": page.active(),
                        "dialogs": page.dialogs(),
                    }),
                    json!({
                        "events": wanted_events,
                        "later": wanted_later,
                        "active": step["active"],
                        "dialogs": step["dialogs"],
                    }),
                )
            } else {
                (
                    json!({"events": toggle_events(&events), "later": toggle_events(&later)}),
                    json!({
                        "events": toggle_events(&wanted_events),
                        "later": toggle_events(&wanted_later),
                    }),
                )
            };
            if actual != wanted {
                failures.push(format!(
                    "{name} step {index} {input:?}:\n  div:      {actual}\n  chromium: {wanted}"
                ));
                break;
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn every_scenario_is_replayed_here_or_waits_for_the_backdrop() {
    let oracle = oracle();
    let mut captured: Vec<&str> = oracle["scenarios"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    captured.sort_unstable();
    let mut listed: Vec<&str> = API.iter().chain(ENGINE).chain(BACKDROP).copied().collect();
    listed.sort_unstable();
    assert_eq!(listed, captured);
}

#[test]
fn other_elements_are_not_dialogs() {
    let document = Document::new(200, 200).unwrap();
    let div = Element::create(&document, "div").unwrap();
    document.body().append_child(&div).unwrap();
    let not_a_dialog: Result<(), Error> = Err(Error::InvalidArgument("not a dialog"));
    assert_eq!(
        format!("{:?}", div.show_modal()),
        format!("{not_a_dialog:?}")
    );
    assert_eq!(format!("{:?}", div.show()), format!("{not_a_dialog:?}"));
    assert_eq!(
        format!("{:?}", div.close(None)),
        format!("{not_a_dialog:?}")
    );
    assert_eq!(
        format!("{:?}", div.request_close(None)),
        format!("{not_a_dialog:?}")
    );
    assert_eq!(
        format!("{:?}", div.set_return_value("x")),
        format!("{not_a_dialog:?}")
    );
    assert!(matches!(
        div.return_value(),
        Err(Error::InvalidArgument("not a dialog"))
    ));
}

#[test]
fn invalid_state_errors_carry_divui_text_only() {
    let document = Document::new(200, 200).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    document.body().append_child(&dialog).unwrap();
    dialog.show().unwrap();
    let error = dialog.show_modal().unwrap_err();
    assert_eq!(
        error.to_string(),
        "show_modal() cannot open a dialog that is already open non-modally"
    );
    assert_eq!(
        format!("{error:?}"),
        "InvalidState(\"show_modal() cannot open a dialog that is already open non-modally\")"
    );
    assert!(std::error::Error::source(&error).is_none());
    dialog.close(None).unwrap();
    dialog.show_modal().unwrap();
    assert_eq!(
        dialog.show().unwrap_err().to_string(),
        "show() cannot open a dialog that is already open as a modal"
    );
    dialog.close(None).unwrap();
    dialog.detach().unwrap();
    assert_eq!(
        dialog.show_modal().unwrap_err().to_string(),
        "show_modal() needs the dialog to be connected to a document"
    );
}

#[test]
fn a_toggle_that_has_not_fired_keeps_its_old_state_and_moves_last() {
    let document = Document::new(200, 200).unwrap();
    let body = document.body();
    let (first, second) = (
        Element::create(&document, "dialog").unwrap(),
        Element::create(&document, "dialog").unwrap(),
    );
    for (dialog, id) in [(&first, "first"), (&second, "second")] {
        body.append_child(dialog).unwrap();
        dialog.set_attribute("id", id).unwrap();
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    for dialog in [&first, &second] {
        for kind in ["toggle", "close"] {
            let log = log.clone();
            dialog
                .on(kind, move |event| {
                    log.borrow_mut().push(format!(
                        "{} {} {}>{}",
                        event.event_type,
                        name_of(event.target()),
                        event.old_state,
                        event.new_state
                    ))
                })
                .unwrap();
        }
    }
    first.show().unwrap();
    second.show().unwrap();
    first.close(None).unwrap();
    assert!(log.borrow().is_empty(), "toggle and close wait for a turn");
    assert!(document.has_pending_events().unwrap());
    document.dispatch_pending_events().unwrap();
    assert_eq!(
        *log.borrow(),
        [
            "toggle second closed>open",
            "close first >",
            "toggle first closed>closed",
        ]
    );
    assert!(!document.has_pending_events().unwrap());
}

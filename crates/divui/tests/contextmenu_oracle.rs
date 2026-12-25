//! `contextmenu` from the secondary mouse button against pinned Windows
//! Chromium 147: `tests/fidelity/fixtures/contextmenu-v1/chromium-windows.json`,
//! which `tools/qualification/capture_contextmenu_oracle.py` records.
//!
//! Windows Chromium sends it on release, after `auxclick`, to the element
//! under the pointer at that moment: not to the press target, nor to the
//! common ancestor `auxclick` goes to. Its point is the release point,
//! `button` 2 and `buttons` 0. Off Windows, Div sends it with the press
//! (`pointer_dispatch.rs`), so the replay runs on Windows; the other test
//! checks the same rule at the press.
//!
//! The capture also records Shift+F10 and the menu key, which Div does not
//! turn into `contextmenu` yet; nothing replays that part.

use div::{Document, Element, Modifiers, MouseButton, MouseEventType};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/contextmenu-v1/chromium-windows.json");

const BOX: &str =
    "position: absolute; width: 160px; height: 40px; margin: 0; padding: 0; border: 0";

struct Page {
    document: Document,
    log: Rc<RefCell<Vec<Value>>>,
}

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

impl Page {
    fn new() -> Self {
        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        let wrap = Element::create(&document, "div").unwrap();
        wrap.set_attribute("id", "wrap").unwrap();
        wrap.set_attribute(
            "style",
            "position: absolute; left: 0; top: 0; width: 600px; height: 200px",
        )
        .unwrap();
        body.append_child(&wrap).unwrap();
        for (id, left) in [("a", 20), ("b", 300)] {
            let child = Element::create(&document, "div").unwrap();
            child.set_attribute("id", id).unwrap();
            child
                .set_attribute("style", &format!("{BOX}; left: {left}px; top: 20px"))
                .unwrap();
            wrap.append_child(&child).unwrap();
        }
        let log: Rc<RefCell<Vec<Value>>> = Rc::default();
        for kind in [
            "pointerdown",
            "mousedown",
            "pointerup",
            "mouseup",
            "click",
            "auxclick",
        ] {
            let log = log.clone();
            document
                .on_capture(kind, move |event| {
                    log.borrow_mut()
                        .push(json!([event.event_type, name_of(event.target())]))
                })
                .unwrap();
        }
        let menu_log = log.clone();
        document
            .on_capture("contextmenu", move |event| {
                event.prevent_default();
                let info = event.mouse_info().unwrap();
                menu_log.borrow_mut().push(json!([
                    "contextmenu",
                    name_of(event.target()),
                    whole(info.client.x),
                    whole(info.client.y),
                    event.mouse_button,
                    info.buttons.bits()
                ]))
            })
            .unwrap();
        document.update_all().unwrap();
        Page { document, log }
    }

    fn mouse(&self, kind: MouseEventType, (x, y): (f32, f32)) {
        self.document
            .dispatch_mouse_event(kind, x, y, MouseButton::Secondary, Modifiers::NONE)
            .unwrap();
    }

    /// Make `body` ignore the pointer until the first `pointerdown`, whose
    /// capture listener gives it back.
    fn body_pointer_events_none(&self) {
        let body = self.document.body();
        body.set_attribute("style", "margin: 0; pointer-events: none")
            .unwrap();
        let used = Rc::new(RefCell::new(false));
        let target = body.clone();
        self.document
            .on_capture("pointerdown", move |_| {
                if !used.replace(true) {
                    target.set_attribute("style", "margin: 0").unwrap();
                }
            })
            .unwrap();
    }

    fn run(&self, press: (f32, f32), release: (f32, f32)) -> Value {
        self.document
            .dispatch_mouse_event(
                MouseEventType::Move,
                press.0,
                press.1,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
        self.log.borrow_mut().clear();
        self.mouse(MouseEventType::Down, press);
        if release != press {
            self.document
                .dispatch_mouse_event(
                    MouseEventType::Move,
                    release.0,
                    release.1,
                    MouseButton::Secondary,
                    Modifiers::NONE,
                )
                .unwrap();
            self.log
                .borrow_mut()
                .retain(|entry| entry[0] != "pointermove");
        }
        self.mouse(MouseEventType::Up, release);
        self.document.update_all().unwrap();
        json!(std::mem::take(&mut *self.log.borrow_mut()))
    }
}

/// A whole number as an integer, as the capture's `clientX` is.
fn whole(value: f64) -> Value {
    if value.fract() == 0.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn point(value: &Value) -> (f32, f32) {
    (
        value[0].as_f64().unwrap() as f32,
        value[1].as_f64().unwrap() as f32,
    )
}

#[cfg(target_os = "windows")]
#[test]
fn contextmenu_goes_to_the_element_under_the_release_as_on_windows() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, expected) in oracle["mouse"].as_object().unwrap() {
        let page = Page::new();
        if name.starts_with("body_pointer_events_none") {
            page.body_pointer_events_none();
        }
        let actual = page.run(point(&expected["press"]), point(&expected["release"]));
        if actual != expected["log"] {
            failures.push(format!(
                "{name}:\n  div    {actual}\n  chrome {}",
                expected["log"]
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Off Windows `contextmenu` follows the press: it goes to the element under
/// the pointer once the press's listeners have run, here `a` after the
/// `pointerdown` listener gives `body` the pointer back. Div's rule, the
/// same as the Windows capture's; this moment is not captured.
#[cfg(not(target_os = "windows"))]
#[test]
fn contextmenu_goes_to_the_element_under_the_press() {
    let page = Page::new();
    page.body_pointer_events_none();
    let log = page.run((100.0, 40.0), (380.0, 40.0));
    let menu: Vec<&Value> = log
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry[0] == "contextmenu")
        .collect();
    assert_eq!(menu, [&json!(["contextmenu", "a", 100, 40, 2, 2])], "{log}");
}

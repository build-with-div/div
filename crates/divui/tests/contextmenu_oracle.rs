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
//! Shift+F10 sends it after the F10 `keydown`, the menu key after its
//! `keyup`, unless that key event is cancelled; `button` is -1. Its target
//! is the focused element, and its point the caret at the start of a text
//! control's selection, halfway down, the middle of another element's box,
//! or (1, 1) with nothing focused, truncated to whole pixels.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{
    Document, Element, Key, KeyEventType, Modifiers, MouseButton, MouseEventType,
    SelectionDirection,
};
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
        for (tag, id, style, value) in [
            (
                "button",
                "button",
                format!("{BOX}; left: 20px; top: 300px"),
                "button",
            ),
            (
                "input",
                "field",
                format!("{BOX}; left: 300px; top: 300px; font: 16px monospace"),
                "abcdefghij",
            ),
            (
                "textarea",
                "area",
                format!("{BOX}; left: 500px; top: 300px; height: 100px; font: 16px/20px monospace"),
                "first\nsecond line\nthird",
            ),
            (
                "button",
                "odd",
                format!("{BOX}; left: 20.5px; top: 400.25px; width: 101px; height: 31px"),
                "odd",
            ),
        ] {
            let element = Element::create(&document, tag).unwrap();
            element.set_attribute("id", id).unwrap();
            element.set_attribute("style", &style).unwrap();
            if tag != "input" {
                element.set_text(value).unwrap();
            } else {
                element.set_attribute("value", value).unwrap();
            }
            body.append_child(&element).unwrap();
        }
        let log: Rc<RefCell<Vec<Value>>> = Rc::default();
        for kind in [
            "keydown",
            "keyup",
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

#[cfg(target_os = "windows")]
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

/// These caret x coordinates include the advance of the platform's default
/// monospace font. Only Windows can compare them to the Windows capture;
/// elsewhere the rendered caret supplies the x coordinate instead.
const SYSTEM_FONT_CARET_X: &[&str] = &[
    "field_menu_key",
    "field_selection_menu_key",
    "field_shift_f10",
    "area_line_two_menu_key",
];

fn laid_out_caret_x(document: &Document, field: &Element, start: usize) -> usize {
    field
        .set_selection_range(start, start, SelectionDirection::Forward)
        .unwrap();
    field.set_style("caret-color", "#ff00ff").unwrap();
    // Paint rounds to the nearest pixel. Translate this positive position by
    // half a pixel without changing the editor width, so paint instead shows
    // the integer part of the original caret x (as clientX does).
    field.set_style("margin-left", "-0.5px").unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    let mut caret_x = None;
    for row in bitmap.pixels().chunks_exact(bitmap.stride()) {
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            if pixel == [255, 0, 255, 255] {
                assert_eq!(x, *caret_x.get_or_insert(x), "more than one caret column");
            }
        }
    }
    caret_x.expect("caret must be visible")
}

/// Replay a key scenario: focus as the capture did, then press Shift+F10 or
/// the menu key, cancelling one key event where the capture did.
fn run_key(name: &str, measure_caret: bool) -> (Value, Option<usize>) {
    let page = Page::new();
    let document = &page.document;
    let by_id = |id: &str| document.element_by_id(id).unwrap().unwrap();
    let focus = name.split('_').next().unwrap();
    let mut selection_start = None;
    match focus {
        "nothing" => {}
        "field" | "area" => {
            let field = by_id(focus);
            field.focus().unwrap();
            let (start, end) = match name {
                "field_selection_menu_key" => (2, 6),
                _ if focus == "area" => (9, 9),
                _ => (4, 4),
            };
            selection_start = Some(start);
            field
                .set_selection_range(start, end, SelectionDirection::Forward)
                .unwrap();
        }
        _ => by_id(focus).focus().unwrap(),
    }
    if let Some(prevented) = ["keydown", "keyup"]
        .into_iter()
        .find(|kind| name.ends_with(&format!("{kind}_prevented")))
    {
        document
            .on(prevented, |event| {
                if matches!(event.key(), Some(Key::ContextMenu | Key::Function(10))) {
                    event.prevent_default();
                }
            })
            .unwrap();
    }
    document.update_all().unwrap();
    page.log.borrow_mut().clear();
    let press = |kind, key, modifiers| document.dispatch_key(kind, key, modifiers, false).unwrap();
    if name.contains("shift_f10") {
        let shift = |kind, modifiers| {
            document
                .dispatch_key_event(kind, 16, Some("Shift"), modifiers)
                .unwrap()
        };
        shift(KeyEventType::Down, Modifiers::SHIFT);
        press(KeyEventType::Down, Key::Function(10), Modifiers::SHIFT);
        press(KeyEventType::Up, Key::Function(10), Modifiers::SHIFT);
        shift(KeyEventType::Up, Modifiers::NONE);
    } else {
        press(KeyEventType::Down, Key::ContextMenu, Modifiers::NONE);
        press(KeyEventType::Up, Key::ContextMenu, Modifiers::NONE);
    }
    document.update_all().unwrap();
    let log = std::mem::take(&mut *page.log.borrow_mut());
    let caret_x =
        measure_caret.then(|| laid_out_caret_x(document, &by_id(focus), selection_start.unwrap()));
    (json!(log), caret_x)
}

#[test]
fn keyboard_contextmenu_matches_windows_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, expected) in oracle["keys"].as_object().unwrap() {
        let mut expected = expected["log"].clone();
        let measure_caret =
            !cfg!(target_os = "windows") && SYSTEM_FONT_CARET_X.contains(&name.as_str());
        let (actual, caret_x) = run_key(name, measure_caret);
        if let Some(caret_x) = caret_x {
            let menu = expected
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry[0] == "contextmenu")
                .unwrap();
            menu[2] = json!(caret_x);
        }
        if actual != expected {
            failures.push(format!("{name}:\n  div    {actual}\n  chrome {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

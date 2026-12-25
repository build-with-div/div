//! Focus from a mouse click, links, and the light dismiss of a popover
//! pressed through its source, against pinned Chromium 147:
//! `tests/fidelity/fixtures/click-focus-v1/chromium-windows.json`, which
//! `tools/qualification/capture_click_focus_oracle.py` records.
//!
//! An `a` with `href` takes focus from a click and Enter clicks it; Space
//! does not. A press on a popover's `source` (not a `popovertarget`
//! button) light-dismisses it, and the click that follows runs as usual.

use div::{Document, Element, Event, Key, KeyEventType, Modifiers, MouseButton, MouseEventType};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/click-focus-v1/chromium-windows.json");

/// Captured clicks Div does not replay, and why.
const KNOWN_GAPS: &[(&str, &str)] = &[
    ("frame", "Div has no iframe"),
    ("area", "Div has no image maps, so an area is never hit"),
    (
        "editable",
        "Div has no editing hosts: contenteditable makes nothing focusable",
    ),
];

div::stylesheet!(states {
    :focus-visible { flex-shrink: 7 }
});

struct Page {
    document: Document,
    by_id: BTreeMap<&'static str, Element>,
    log: Rc<RefCell<Vec<Value>>>,
    time_ms: f64,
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

const BOX: &str = "position: absolute; left: 20px; width: 160px; height: 30px; margin: 0";

impl Page {
    fn new() -> Self {
        let document = Document::new(800, 600).unwrap();
        document.adopt_stylesheet(&states::SHEET).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        let mut page = Page {
            document,
            by_id: BTreeMap::new(),
            log: Rc::default(),
            time_ms: 0.0,
        };
        let at = |top: u32| format!("{BOX}; top: {top}px");
        page.add(
            &body,
            "a",
            "link",
            &[("href", "#target"), ("style", &at(0))],
        );
        page.add(&body, "a", "plain-a", &[("style", &at(40))]);
        let select = page.add(&body, "select", "select", &[("style", &at(80))]);
        for text in ["one", "two"] {
            let option = Element::create(&page.document, "option").unwrap();
            option.set_text(text).unwrap();
            select.append_child(&option).unwrap();
        }
        for (id, top, attribute) in [
            ("listbox", 80, ("size", "3")),
            ("multiple", 160, ("multiple", "")),
        ] {
            let style = format!("{BOX}; left: 220px; top: {top}px; height: 60px");
            let select = page.add(&body, "select", id, &[attribute, ("style", &style)]);
            for text in ["one", "two", "three"] {
                let option = Element::create(&page.document, "option").unwrap();
                option.set_text(text).unwrap();
                select.append_child(&option).unwrap();
            }
        }
        let details = page.add(&body, "details", "details", &[("style", &at(120))]);
        page.add(&details, "summary", "summary", &[])
            .set_text("summary")
            .unwrap();
        page.add(
            &body,
            "div",
            "editable",
            &[("contenteditable", ""), ("style", &at(160))],
        )
        .set_text("editable")
        .unwrap();
        page.add(
            &body,
            "div",
            "tabindex",
            &[("tabindex", "0"), ("style", &at(280))],
        );
        page.add(
            &body,
            "div",
            "tabindex-1",
            &[("tabindex", "-1"), ("style", &at(320))],
        );
        page.add(&body, "button", "button", &[("style", &at(360))]);
        let right = |top: u32| format!("{BOX}; left: 400px; top: {top}px");
        page.add(&body, "button", "src", &[("style", &right(0))]);
        page.add(
            &body,
            "button",
            "invoker",
            &[("popovertarget", "p2"), ("style", &right(40))],
        );
        for (id, top) in [("p1", 200), ("p2", 300)] {
            let style = format!("left: 400px; top: {top}px; margin: 0; width: 100px; height: 50px");
            let popover = page.add(&body, "div", id, &[("popover", ""), ("style", &style)]);
            for kind in ["beforetoggle", "toggle"] {
                let log = page.log.clone();
                popover
                    .on(kind, move |event| {
                        log.borrow_mut().push(json!([
                            event.event_type,
                            id,
                            event.new_state,
                            name_of(event.source())
                        ]))
                    })
                    .unwrap();
            }
        }
        for kind in [
            "pointerdown",
            "mousedown",
            "pointerup",
            "mouseup",
            "click",
            "keydown",
            "keyup",
        ] {
            let log = page.log.clone();
            body.on_capture(kind, move |event| {
                log.borrow_mut()
                    .push(json!([event.event_type, name_of(event.target())]))
            })
            .unwrap();
        }
        let log = page.log.clone();
        body.on_capture("focusin", move |event| {
            log.borrow_mut()
                .push(json!(["focusin", name_of(event.target())]))
        })
        .unwrap();
        let log = page.log.clone();
        let document = page.document.clone();
        body.on("pointerdown", move |_: &Event| {
            let [focused, visible] = state(&document);
            log.borrow_mut()
                .push(json!(["after-pointerdown", focused, visible]));
        })
        .unwrap();
        page.settle();
        page.log.borrow_mut().clear();
        page
    }

    fn add(
        &mut self,
        parent: &Element,
        tag: &str,
        id: &'static str,
        attributes: &[(&str, &str)],
    ) -> Element {
        let element = Element::create(&self.document, tag).unwrap();
        parent.append_child(&element).unwrap();
        element.set_attribute("id", id).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        self.by_id.insert(id, element.clone());
        element
    }

    fn settle(&mut self) {
        self.time_ms += 16.0;
        self.document.begin_frame(self.time_ms).unwrap();
        self.document.update_all().unwrap();
    }

    fn centre(&self, id: &str) -> (f32, f32) {
        self.document.update_all().unwrap();
        let rect = self.by_id[id].bounding_rect().unwrap().unwrap();
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn mouse(&self, kind: MouseEventType, (x, y): (f32, f32)) {
        self.document
            .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
            .unwrap();
    }

    fn take_log(&self) -> Value {
        json!(std::mem::take(&mut *self.log.borrow_mut()))
    }

    fn open_state(&self) -> Value {
        let open: Vec<&str> = ["p1", "p2"]
            .into_iter()
            .filter(|id| self.by_id[id].is_popover_open().unwrap())
            .collect();
        json!(open)
    }
}

/// `[focused element, whether it matches :focus-visible]`, as the capture's
/// `state()`.
fn state(document: &Document) -> [Value; 2] {
    document.update_all().unwrap();
    match document.focused_element().unwrap() {
        None => [json!("BODY"), json!(false)],
        Some(focused) => {
            let visible = focused.computed_style().unwrap().flex_shrink == 7.0;
            [name_of(Some(focused)), json!(visible)]
        }
    }
}

#[test]
fn a_click_focuses_as_chromium_does() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (target, expected) in oracle["clicks"].as_object().unwrap() {
        if KNOWN_GAPS.iter().any(|(gap, _)| gap == target) {
            continue;
        }
        let mut page = Page::new();
        let point = page.centre(target);
        page.mouse(MouseEventType::Down, point);
        let after_press = state(&page.document);
        page.mouse(MouseEventType::Up, point);
        page.settle();
        let actual = json!({
            "after_press": after_press,
            "after_click": state(&page.document),
            "log": page.take_log(),
        });
        if &actual != expected {
            failures.push(format!("{target}:\n  div    {actual}\n  chrome {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_known_gaps_still_differ() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    // The gaps Div builds must still differ, or the gap is closed.
    for target in ["editable"] {
        let expected = &oracle["clicks"][target];
        let mut page = Page::new();
        let point = page.centre(target);
        page.mouse(MouseEventType::Down, point);
        page.mouse(MouseEventType::Up, point);
        page.settle();
        assert_ne!(
            json!(state(&page.document)),
            expected["after_click"],
            "{target}"
        );
    }
}

#[test]
fn enter_clicks_a_focused_link_and_space_does_not() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    for (name, key) in [("Enter", Key::Enter), (" ", Key::Space)] {
        let mut page = Page::new();
        page.by_id["link"].focus().unwrap();
        page.take_log();
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            page.document
                .dispatch_key(kind, key.clone(), Modifiers::NONE, false)
                .unwrap();
        }
        page.settle();
        let actual = json!({"log": page.take_log(), "state": state(&page.document)});
        assert_eq!(actual, oracle["keys"][name], "{name:?}");
    }
}

#[test]
fn a_press_on_a_popover_source_light_dismisses_it() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, button, popover) in [
        ("source_press", "src", "p1"),
        ("source_press_toggling", "src", "p1"),
        ("invoker_press", "invoker", "p2"),
    ] {
        let mut page = Page::new();
        let point = page.centre(button);
        let source = page.by_id[button].clone();
        let target = page.by_id[popover].clone();
        if name == "invoker_press" {
            page.mouse(MouseEventType::Down, point);
            page.mouse(MouseEventType::Up, point);
        } else {
            target.show_popover(Some(&source)).unwrap();
        }
        if name == "source_press_toggling" {
            let (popover, from) = (target.clone(), source.clone());
            source
                .on("click", move |_| {
                    popover.toggle_popover(None, Some(&from)).unwrap();
                })
                .unwrap();
        }
        page.settle();
        page.take_log();
        let open_before = page.open_state();
        page.mouse(MouseEventType::Down, point);
        let open_after_press = page.open_state();
        page.mouse(MouseEventType::Up, point);
        page.settle();
        let actual = json!({
            "open_before": open_before,
            "open_after_press": open_after_press,
            "open_after_click": page.open_state(),
            "log": page.take_log(),
        });
        let expected = &oracle["popovers"][name];
        if &actual != expected {
            failures.push(format!("{name}:\n  div    {actual}\n  chrome {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_link_loses_focus_with_its_href() {
    let page = Page::new();
    let link = &page.by_id["link"];
    link.focus().unwrap();
    assert!(link.has_focus().unwrap());
    link.remove_attribute("href").unwrap();
    assert!(!link.has_focus().unwrap());
    assert!(page.by_id["plain-a"].focus().is_err() || !page.by_id["plain-a"].has_focus().unwrap());
}

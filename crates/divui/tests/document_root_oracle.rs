//! A Div document's `html` and `body` elements against pinned Chromium 147.
//!
//! `tools/qualification/capture_document_root_oracle.py` records, for each
//! case in `tests/fidelity/fixtures/document-root-v1/`, the geometry of
//! Chromium's `html` and `body` at a 640x360 viewport on a standards-mode
//! page with no style sheet: the bounding client rectangle, the client,
//! scroll and offset sizes and offsets, and the computed margins. This test
//! builds the same body content in a Div document under
//! `StylePreset::BROWSER` and compares every value. A value listed in
//! `KNOWN_DIFFERENCES` must still differ from Chromium; every other one must
//! equal it.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::BTreeSet;

use div::prelude::*;
use div::typed_style::Length;
use div::StylePreset;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/document-root-v1/chromium-linux.json");

/// The values Div does not match yet, as `case/element/field`, with their
/// owners.
const KNOWN_DIFFERENCES: &[(&str, &[&str])] = &[];

/// The recorded fields this test does not compare, with the reason.
const NOT_COMPARED: &[(&str, &str)] = &[
    (
        "client-left-top",
        "clientLeft and clientTop are the border widths, 0 on every page here; Div has no getter",
    ),
    (
        "width-height",
        "the computed width and height equal the rectangle's size on these pages, which give \
         html and body no padding or border",
    ),
];

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

fn number(value: f64) -> Value {
    if value.fract() == 0.0 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

fn length(value: Length) -> String {
    assert!(value.is_fixed(), "{value:?} is not a px length");
    let value = value.value();
    if value.fract() == 0.0 {
        format!("{}px", value as i64)
    } else {
        format!("{value}px")
    }
}

/// Build the case's body content, as the capture script does.
fn build(document: &Document, parent: &Element, child: &Value) {
    let [tag, style, children] = [&child[0], &child[1], &child[2]];
    let element = Element::create(document, tag.as_str().unwrap()).unwrap();
    let style = style.as_str().unwrap();
    if !style.is_empty() {
        element.set_attribute("style", style).unwrap();
    }
    for child in children.as_array().unwrap() {
        build(document, &element, child);
    }
    parent.append_child(&element).unwrap();
}

/// Div's values for one element, keyed and spelt as the oracle records them.
fn measure(element: &Element) -> Vec<(&'static str, Value)> {
    let rect = element.bounding_rect().unwrap().expect("a layout box");
    let style = element.computed_style().unwrap();
    vec![
        (
            "rect",
            Value::from(
                [rect.x, rect.y, rect.width, rect.height]
                    .map(|value| number(f64::from(value)))
                    .to_vec(),
            ),
        ),
        (
            "client",
            Value::from(vec![
                element.client_width().unwrap(),
                element.client_height().unwrap(),
            ]),
        ),
        (
            "scroll",
            Value::from(vec![
                element.scroll_width().unwrap(),
                element.scroll_height().unwrap(),
            ]),
        ),
        (
            "offset",
            Value::from(vec![
                element.offset_left().unwrap(),
                element.offset_top().unwrap(),
                element.offset_width().unwrap(),
                element.offset_height().unwrap(),
            ]),
        ),
        ("margin-top", Value::from(length(style.margin_top))),
        ("margin-right", Value::from(length(style.margin_right))),
        ("margin-bottom", Value::from(length(style.margin_bottom))),
        ("margin-left", Value::from(length(style.margin_left))),
        (
            "display",
            Value::from(format!("{:?}", style.display).to_ascii_lowercase()),
        ),
    ]
}

/// Chromium's value for `field`, in the shape `measure` gives.
fn chromium(record: &Value, field: &str) -> Value {
    match field {
        // clientLeft and clientTop are not compared (`NOT_COMPARED`).
        "client" => Value::from(record["client"].as_array().unwrap()[2..].to_vec()),
        _ => record[field].clone(),
    }
}

#[test]
fn html_and_body_measure_as_chromium() {
    let oracle = oracle();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let [width, height] = [0, 1].map(|axis| oracle["viewport"][axis].as_i64().unwrap() as i32);
    let known: BTreeSet<&str> = KNOWN_DIFFERENCES
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    let mut differences = BTreeSet::new();
    let mut report = Vec::new();
    for (case, record) in oracle["cases"].as_object().unwrap() {
        let document = Document::new(width, height).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let body = document.body();
        for (name, value) in record["body_attributes"].as_object().unwrap() {
            body.set_attribute(name, value.as_str().unwrap()).unwrap();
        }
        for child in record["children"].as_array().unwrap() {
            build(&document, &body, child);
        }
        for (name, element) in [
            ("html", document.document_element()),
            ("body", body.clone()),
        ] {
            for (field, div_value) in measure(&element) {
                let expected = chromium(&record[name], field);
                if div_value != expected {
                    let key = format!("{case}/{name}/{field}");
                    report.push(format!("{key}: Div {div_value}, Chromium {expected}"));
                    differences.insert(key);
                }
            }
        }
    }
    let known: BTreeSet<String> = known.into_iter().map(str::to_owned).collect();
    assert_eq!(
        differences,
        known,
        "the differences changed:\n{}",
        report.join("\n")
    );
    assert_eq!(NOT_COMPARED.len(), 2);
}

/// The document's elements: `html` under the viewport, holding `body`.
#[test]
fn the_document_is_made_with_html_and_body() {
    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let body = document.body();
    assert_eq!(html.local_name().unwrap().as_deref(), Some("html"));
    assert_eq!(body.local_name().unwrap().as_deref(), Some("body"));
    assert!(html.parent().unwrap().is_none());
    assert!(body.parent().unwrap().unwrap().is_same_node(&html).unwrap());
    assert!(html
        .first_child()
        .unwrap()
        .unwrap()
        .is_same_node(&body)
        .unwrap());
    // Content cannot make another one, nor move, detach or remove them.
    assert!(Element::create(&document, "html").is_err());
    assert!(Element::create(&document, "body").is_err());
    let div = Element::create(&document, "div").unwrap();
    body.append_child(&div).unwrap();
    assert!(div.append_child(&body).is_err());
    assert!(body.detach().is_err());
    assert!(body.remove().is_err());
    assert!(html.detach().is_err());
    assert!(html.remove_child(&body).is_err());
    // A copy of either would be a second `html` or `body`; other elements
    // clone as before.
    assert!(html.clone_subtree().is_err());
    assert!(body.clone_subtree().is_err());
    assert!(div.clone_subtree().unwrap().parent().unwrap().is_none());
    // Replacing or removing the document element's children would remove
    // `body`; `remove_all_children` then removes none of them. `body`'s own
    // children can be replaced and removed.
    let side = Element::create(&document, "div").unwrap();
    html.insert_before(&side, &body).unwrap();
    assert!(html.set_text("text").is_err());
    assert!(html.remove_all_children().is_err());
    assert!(side.parent().unwrap().unwrap().is_same_node(&html).unwrap());
    side.remove().unwrap();
    body.remove_all_children().unwrap();
    assert!(body.first_child().unwrap().is_none());
    body.set_text("text").unwrap();
    assert_eq!(body.text_content().unwrap(), "text");
    assert!(body.parent().unwrap().unwrap().is_same_node(&html).unwrap());
}

/// Below `html`'s box the canvas is still the root element's: a press there
/// targets `html` and bubbles to the document.
#[test]
fn empty_space_presses_target_html() {
    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let html_log = heard.clone();
    let html_listener = html
        .on("pointerdown", move |_| html_log.borrow_mut().push("html"))
        .unwrap();
    let document_log = heard.clone();
    let document_listener = document
        .on("pointerdown", move |_| {
            document_log.borrow_mut().push("document")
        })
        .unwrap();
    document
        .dispatch_pointer_input(PointerInput::mouse(PointerInputKind::Down, 320.0, 200.0))
        .unwrap();
    assert_eq!(*heard.borrow(), ["html", "document"]);
    assert!(document
        .hit_test(320.0, 200.0)
        .unwrap()
        .unwrap()
        .is_same_node(&html)
        .unwrap());
    html_listener.remove().unwrap();
    document_listener.remove().unwrap();
}

/// A press outside a modal dialog lands on its `::backdrop` and targets the
/// dialog. Once `open` is removed the dialog has no box and content outside
/// it is still inert, so the press targets `html`. The dialog-v1 capture
/// records both (`click_inert`, `remove_open_attribute`).
#[test]
fn presses_outside_a_modal_dialog_target_its_backdrop_then_html() {
    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let outside = Element::create(&document, "div").unwrap();
    outside.set_attribute("style", "height: 300px").unwrap();
    document.body().append_child(&outside).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    document.body().append_child(&dialog).unwrap();
    dialog.show_modal().unwrap();
    let hit = |x, y| document.hit_test(x, y).unwrap().unwrap();
    assert!(hit(5.0, 100.0).is_same_node(&dialog).unwrap());
    assert!(hit(5.0, 350.0).is_same_node(&dialog).unwrap());
    dialog.remove_attribute("open").unwrap();
    assert!(hit(5.0, 100.0).is_same_node(&html).unwrap());
    assert!(hit(5.0, 350.0).is_same_node(&html).unwrap());
}

/// The node a document listener's events name as their current target is
/// the viewport, which stands for the document: it refuses children,
/// attributes, classes and style.
#[test]
fn the_viewport_refuses_children_attributes_and_style() {
    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let current = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = current.clone();
    let listener = document
        .on("pointerdown", move |event| {
            *seen.borrow_mut() = event.current_target();
        })
        .unwrap();
    document
        .dispatch_pointer_input(PointerInput::mouse(PointerInputKind::Down, 320.0, 200.0))
        .unwrap();
    let viewport = current.borrow_mut().take().unwrap();
    assert_eq!(viewport.local_name().unwrap(), None);
    let child = Element::create(&document, "div").unwrap();
    assert!(viewport.append_child(&child).is_err());
    assert!(viewport.set_attribute("style", "color: red").is_err());
    assert!(viewport.add_class("x").is_err());
    assert!(viewport.apply_style(&div::style! { color: red }).is_err());
    assert!(viewport.set_text("text").is_err());
    assert!(viewport.remove_all_children().is_err());
    assert!(viewport.clone_subtree().is_err());
    assert!(html.parent().unwrap().is_none());
    listener.remove().unwrap();
}

/// CSSOM View's `offsetParent` walks an element's ancestors and stops at
/// `body`: an element in `body` has `body` as its offset parent, one under
/// `html` but outside `body` has none, and `body` and `html` have none.
#[test]
fn offset_parents_stop_at_body() {
    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let body = document.body();
    let inside = Element::create(&document, "div").unwrap();
    body.append_child(&inside).unwrap();
    let nested = Element::create(&document, "span").unwrap();
    inside.append_child(&nested).unwrap();
    let outside = Element::create(&document, "div").unwrap();
    html.append_child(&outside).unwrap();
    let parent = |element: &Element| element.offset_parent().unwrap();
    assert!(parent(&inside).unwrap().is_same_node(&body).unwrap());
    assert!(parent(&nested).unwrap().is_same_node(&body).unwrap());
    assert!(parent(&outside).is_none());
    assert!(parent(&body).is_none());
    assert!(parent(&html).is_none());
}

/// The document element is the scrolling element (CSSOM View
/// `document.scrollingElement`): its scroll offsets are the viewport's.
#[test]
fn the_document_element_scrolls_the_viewport() {
    let document = Document::new(640, 360).unwrap();
    let block = Element::create(&document, "div").unwrap();
    block.set_attribute("style", "height: 1000px").unwrap();
    document.body().append_child(&block).unwrap();
    let html = document.document_element();
    html.scroll_to(0.0, 300.0).unwrap();
    assert_eq!(html.scroll_top().unwrap(), 300.0);
    assert_eq!(document.body().scroll_top().unwrap(), 0.0);
    let rect = block.bounding_rect().unwrap().unwrap();
    assert_eq!(rect.y, -300.0);
}

const KEYBOARD_ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/keyboard-scroll-v1/chromium-linux-x11.json");
const FOCUS_ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/focus-navigation-v1/chromium-linux-x11.json");

/// Send a keydown and record where it is heard: `name:phase`.
fn keydown_route(document: &Document, listeners: &[(&'static str, Element)]) -> Vec<String> {
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut handles = Vec::new();
    for (name, element) in listeners {
        let (log, name) = (log.clone(), *name);
        handles.push(
            element
                .on("keydown", move |event| {
                    log.borrow_mut()
                        .push(format!("{name}:{:?}", event.phase().unwrap()));
                })
                .unwrap(),
        );
    }
    let document_log = log.clone();
    handles.push(
        document
            .on("keydown", move |event| {
                document_log
                    .borrow_mut()
                    .push(format!("document:{:?}", event.phase().unwrap()));
            })
            .unwrap(),
    );
    document
        .dispatch_key(KeyEventType::Down, Key::ArrowDown, Modifiers::NONE, false)
        .unwrap();
    for handle in handles {
        handle.remove().unwrap();
    }
    let route = log.borrow().clone();
    route
}

/// With nothing focused, and after `blur()`, a keydown targets the body and
/// bubbles to `html` and the document.
///
/// The target is Chromium 147's: keyboard-scroll-v1's `root` scenario sends
/// a key with nothing focused, and focus-navigation-v1's `blurred` scenario
/// one after `blur()`; both record the keydown's target as `body`. The
/// bubbling route, body to `html` to the document, is the DOM Standard's
/// event path (2.9, "Dispatching events": an element's parent, then the
/// document); neither oracle records it, as both log at the window.
#[test]
fn unfocused_key_events_target_the_body() {
    let keyboard: Value = serde_json::from_str(KEYBOARD_ORACLE).unwrap();
    let root = &keyboard["scales"]["1.0"]["root"][0];
    assert_eq!(root["input"][0], "key");
    assert_eq!(root["events"][0]["type"], "keydown");
    assert_eq!(root["events"][0]["target"], "body");
    let focus: Value = serde_json::from_str(FOCUS_ORACLE).unwrap();
    let blurred = &focus["scenarios"]["blurred"];
    assert_eq!(blurred[1]["input"][1], "blur-active");
    assert_eq!(blurred[1]["active"], "body");
    assert_eq!(blurred[2]["events"][0]["type"], "keydown");
    assert_eq!(blurred[2]["events"][0]["target"], "body");

    let document = Document::new(640, 360).unwrap();
    let html = document.document_element();
    let body = document.body();
    let button = Element::create(&document, "button").unwrap();
    body.append_child(&button).unwrap();
    let listeners = [("html", html), ("body", body)];
    let expected = ["body:Target", "html:Bubble", "document:Bubble"];
    assert_eq!(keydown_route(&document, &listeners), expected);
    button.focus().unwrap();
    assert!(button.has_focus().unwrap());
    button.blur().unwrap();
    assert!(!button.has_focus().unwrap());
    assert_eq!(keydown_route(&document, &listeners), expected);
}

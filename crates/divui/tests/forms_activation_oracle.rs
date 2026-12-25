//! Label activation, form submission and form reset against pinned Chromium
//! 147.
//!
//! `tests/fidelity/fixtures/forms-activation-v1/chromium-linux.json` comes
//! from `tools/qualification/capture_forms_activation_oracle.py`. Each
//! scenario is a tree, listeners and steps. This test builds the same tree,
//! performs the same steps through the public API, and compares after every
//! step: the events in order with their targets, a click's position, `detail`
//! and Shift, a `submit`'s submitter, the error a call returned, the focused
//! element, the elements that match `:hover`, `:active` and
//! `:focus-visible`, and the controls' states.
//!
//! `KNOWN_DIFFERENCES` lists every step's part where Div differs, by its
//! cause, with the value Div has there. Each must still differ in exactly that
//! way; every other part must equal Chromium's.

use div::prelude::*;
use div::{Error, Modifiers, PointerInput, PointerInputKind};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/forms-activation-v1/chromium-linux.json");

/// Where Div differs from Chromium: a cause, and each `scenario/step/part`
/// with what Div has there. The value isn't a target. It is here so that any
/// other change to a listed part still fails.
const KNOWN_DIFFERENCES: &[(&str, &[(&str, &str)])] = &[
    (
        "a select has no value until one is chosen, where Chromium selects its first option",
        &[
            ("enter_in_select/0/controls", r#"{"a":{"value":""}}"#),
            ("enter_in_select/1/controls", r#"{"a":{"value":""}}"#),
            ("label_select/0/controls", r#"{"c":{"value":""}}"#),
        ],
    ),
    (
        "a select focused by a click doesn't match :focus-visible",
        &[("label_select/0/focus_visible", r#"[]"#)],
    ),
    (
        "Enter in a select or color input opens no popup, which takes the keyup in Chromium",
        &[
            (
                "enter_in_color/1/events",
                r#"[["keydown","a"],["keypress","a"],["click","a",{"bubbles":true,"cancelable":true,"detail":0,"shift":false,"x":0.0,"y":0.0}],["keyup","a"]]"#,
            ),
            (
                "enter_in_select/1/events",
                r#"[["keydown","a"],["keypress","a"],["keyup","a"]]"#,
            ),
        ],
    ),
    (
        "a disabled control gets the mouse events that Chromium withholds",
        &[
            (
                "click_submit_disabled/0/events",
                r#"[["mousedown","b",{"detail":1,"shift":false,"x":153.0,"y":53.0}],["mouseup","b",{"detail":1,"shift":false,"x":153.0,"y":53.0}]]"#,
            ),
            (
                "inside_disabled_button/0/events",
                r#"[["mousedown","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["mouseup","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}]]"#,
            ),
            (
                "label_disabled_nested/1/events",
                r#"[["mousedown","c",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["mouseup","c",{"detail":1,"shift":false,"x":23.0,"y":23.0}]]"#,
            ),
            (
                "reset_disabled_button/0/events",
                r#"[["mousedown","r",{"detail":1,"shift":false,"x":153.0,"y":53.0}],["mouseup","r",{"detail":1,"shift":false,"x":153.0,"y":53.0}]]"#,
            ),
        ],
    ),
    (
        "a press and a release on different elements click the released one, \
         where Chromium clicks their nearest common ancestor",
        &[
            ("state_for/6/controls", r#"{"c":{"checked":false}}"#),
            (
                "state_for/6/events",
                r#"[["mouseup","c",{"detail":1,"shift":false,"x":153.0,"y":13.0}],["click","c",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":153.0,"y":13.0}],["input","c"],["change","c"]]"#,
            ),
        ],
    ),
    (
        "a drag over a label's text selects nothing, so it clicks and activates",
        &[
            ("label_select_text/3/controls", r#"{"c":{"checked":true}}"#),
            (
                "label_select_text/3/events",
                r#"[["mouseup","s",{"detail":1,"shift":false,"x":73.0,"y":53.0}],["click","s",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":73.0,"y":53.0}],["focus","c"],["focusin","c"],["click","c",{"bubbles":true,"cancelable":true,"detail":0,"shift":false,"x":73.0,"y":53.0}],["input","c"],["change","c"]]"#,
            ),
            ("label_select_text/3/focus", r#""c""#),
        ],
    ),
    (
        "click() on a button whose real click is being dispatched does nothing",
        &[(
            "submit_clicks_submit/0/events",
            r#"[["mousedown","b",{"detail":1,"shift":false,"x":153.0,"y":53.0}],["focus","b"],["focusin","b"],["mouseup","b",{"detail":1,"shift":false,"x":153.0,"y":53.0}],["click","b",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":153.0,"y":53.0}],["submit","f",{"bubbles":true,"cancelable":true,"submitter":"b"}]]"#,
        )],
    ),
    (
        "focus() puts the caret after the value, where Chromium puts it before",
        &[
            ("enter_on_reset/1/controls", r#"{"t":{"value":"vx"}}"#),
            ("enter_on_reset/2/controls", r#"{"t":{"value":"vx"}}"#),
            ("reset_edited/1/controls", r#"{"t":{"value":"onex"}}"#),
        ],
    ),
    (
        "a value attribute set after an edit changes the live value",
        &[
            (
                "reset_after_attribute/2/controls",
                r#"{"c":{"checked":true},"t":{"value":"three"}}"#,
            ),
            (
                "reset_after_attribute/3/controls",
                r#"{"c":{"checked":true},"t":{"value":"three"}}"#,
            ),
        ],
    ),
    (
        "removing a value attribute keeps the live value, also without an edit",
        &[
            (
                "reset_after_attribute/5/controls",
                r#"{"c":{"checked":true},"t":{"value":"three"}}"#,
            ),
            (
                "reset_after_attribute/6/controls",
                r#"{"c":{"checked":false},"t":{"value":"three"}}"#,
            ),
        ],
    ),
    (
        "a label hovers the control it names now, where Chromium waits for the next move",
        &[("label_listener_changes_for/0/hover", r#"["l","d"]"#)],
    ),
    (
        "a dialog that closes under the pointer stays hovered until the next move",
        &[
            ("dialog_formmethod/2/hover", r#"["d","f","b"]"#),
            ("dialog_formmethod_only/1/hover", r#"["d","f","b"]"#),
            ("dialog_submit/1/hover", r#"["d","f","b"]"#),
        ],
    ),
    (
        "the element a closed dialog took the focus from keeps its :focus-visible style",
        &[
            ("dialog_formmethod_only/1/focus_visible", r#"["b"]"#),
            ("dialog_request_submit/1/focus_visible", r#"["d"]"#),
            ("dialog_submit/1/focus_visible", r#"["b"]"#),
            ("dialog_submit_without_value/2/focus_visible", r#"["a"]"#),
        ],
    ),
    (
        "a toggled details fires input and change",
        &[(
            "inside_details/1/events",
            r#"[["mousedown","s",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["focus","s"],["focusin","s"],["mouseup","s",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["click","s",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":23.0,"y":23.0}],["input","x"],["change","x"]]"#,
        )],
    ),
    (
        "a link can't be focused",
        &[
            (
                "inside_link/0/events",
                r#"[["mousedown","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["mouseup","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["click","x",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":23.0,"y":23.0}]]"#,
            ),
            ("inside_link/0/focus", r#"null"#),
        ],
    ),
    (
        "a meter and a progress can be focused",
        &[
            (
                "inside_meter/0/events",
                r#"[["mousedown","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["focus","x"],["focusin","x"],["mouseup","x",{"detail":1,"shift":false,"x":23.0,"y":23.0}],["click","x",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":23.0,"y":23.0}],["blur","x"],["focusout","x"],["focus","c"],["focusin","c"],["click","c",{"bubbles":true,"cancelable":true,"detail":0,"shift":false,"x":23.0,"y":23.0}],["input","c"],["change","c"]]"#,
            ),
            (
                "label_meter/0/events",
                r#"[["mousedown","l",{"detail":1,"shift":false,"x":13.0,"y":13.0}],["mouseup","l",{"detail":1,"shift":false,"x":13.0,"y":13.0}],["click","l",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":13.0,"y":13.0}],["focus","c"],["focusin","c"],["click","c",{"bubbles":true,"cancelable":true,"detail":0,"shift":false,"x":13.0,"y":13.0}]]"#,
            ),
            ("label_meter/0/focus", r#""c""#),
            (
                "label_progress/0/events",
                r#"[["mousedown","l",{"detail":1,"shift":false,"x":13.0,"y":13.0}],["mouseup","l",{"detail":1,"shift":false,"x":13.0,"y":13.0}],["click","l",{"bubbles":true,"cancelable":true,"detail":1,"shift":false,"x":13.0,"y":13.0}],["focus","c"],["focusin","c"],["click","c",{"bubbles":true,"cancelable":true,"detail":0,"shift":false,"x":13.0,"y":13.0}]]"#,
            ),
            ("label_progress/0/focus", r#""c""#),
        ],
    ),
];

const EVENTS: &[&str] = &[
    "mousedown",
    "mouseup",
    "click",
    "dblclick",
    "auxclick",
    "keydown",
    "keypress",
    "keyup",
    "focus",
    "blur",
    "focusin",
    "focusout",
    "beforeinput",
    "input",
    "change",
    "submit",
    "reset",
];

// The states show through the cascade, so their restyles are tested too. None
// of these properties affects an absolute box.
div::stylesheet!(states {
    :hover { order: 7 }
    :active { flex-grow: 7 }
    :focus-visible { flex-shrink: 7 }
});

struct Page {
    document: Document,
    /// In tree order, as the capture lists them.
    elements: Vec<(String, Element)>,
    events: Rc<RefCell<Vec<Value>>>,
    pressed: bool,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    let attributes = element.attributes().unwrap();
    attributes
        .into_iter()
        .find_map(|(key, value)| (key == name).then_some(value))
}

impl Page {
    fn new(scenario: &Value) -> Rc<RefCell<Self>> {
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        )
        .unwrap();
        // The capture's page has Chromium's own style sheet.
        document
            .set_style_preset(div::StylePreset::BROWSER)
            .unwrap();
        document.adopt_stylesheet(&states::SHEET).unwrap();
        document.body().set_attribute("style", "margin:0").unwrap();
        let mut page = Self {
            document,
            elements: Vec::new(),
            events: Rc::default(),
            pressed: false,
        };
        for node in scenario["tree"].as_array().unwrap() {
            let element = page.build(node);
            page.document.body().append_child(&element).unwrap();
        }
        for (id, element) in &page.elements {
            for kind in EVENTS {
                let events = page.events.clone();
                let id = id.clone();
                element
                    .on_capture(kind, move |event| {
                        if attribute(&event.target().unwrap(), "id").as_deref() == Some(id.as_str())
                        {
                            events.borrow_mut().push(record(event, &id));
                        }
                    })
                    .unwrap();
            }
        }
        let page = Rc::new(RefCell::new(page));
        for listener in scenario["listeners"].as_array().unwrap() {
            let operation = listener[2].clone();
            let target = page.borrow().element(text(&listener[1]));
            let weak = Rc::downgrade(&page);
            target
                .on(text(&listener[0]), move |event| match text(&operation[0]) {
                    "prevent" => event.prevent_default(),
                    "stop" => event.stop_propagation(),
                    _ => {
                        let page = weak.upgrade().unwrap();
                        let result = Self::run(&page, &operation);
                        assert!(result.is_ok(), "{operation}: {result:?}");
                    }
                })
                .unwrap();
        }
        page
    }

    fn build(&mut self, node: &Value) -> Element {
        let element = Element::create(&self.document, text(&node[0])).unwrap();
        let id = text(&node[1]);
        element.set_attribute("id", id).unwrap();
        self.elements.push((id.to_owned(), element.clone()));
        for (name, value) in node[2].as_object().unwrap() {
            element.set_attribute(name, text(value)).unwrap();
        }
        for child in node[3].as_array().unwrap() {
            if let Some(data) = child.as_str() {
                element.append_text_node(data).unwrap();
            } else {
                element.append_child(&self.build(child)).unwrap();
            }
        }
        element
    }

    fn element(&self, id: &str) -> Element {
        self.elements
            .iter()
            .find(|(name, _)| name == id)
            .unwrap()
            .1
            .clone()
    }

    fn pointer(
        page: &Rc<RefCell<Self>>,
        kind: PointerInputKind,
        id: &str,
        button: MouseButton,
        count: u32,
        modifiers: Modifiers,
    ) {
        let (document, element) = {
            let page = page.borrow();
            (page.document.clone(), page.element(id))
        };
        let bounds = element.bounding_rect().unwrap().unwrap();
        let input = PointerInput::mouse(kind, bounds.x + 3.0, bounds.y + 3.0)
            .with_button(button)
            .with_modifiers(modifiers)
            .with_click_count(count);
        document.dispatch_pointer_input(input).unwrap();
    }

    /// Perform one operation of the capture.
    fn run(page: &Rc<RefCell<Self>>, operation: &Value) -> Result<(), Error> {
        let name = text(&operation[0]);
        let argument = &operation[1];
        let modifiers = operation[2]
            .as_array()
            .map_or(Modifiers::NONE, |modifiers| {
                modifiers
                    .iter()
                    .fold(Modifiers::NONE, |all, modifier| match text(modifier) {
                        "Shift" => all | Modifiers::SHIFT,
                        "Control" => all | Modifiers::CTRL,
                        other => panic!("unknown modifier {other}"),
                    })
            });
        let document = page.borrow().document.clone();
        if name == "key" {
            let key = match text(argument) {
                "Enter" => Key::Enter,
                " " => Key::Space,
                other => Key::Char(other.chars().next().unwrap()),
            };
            document.dispatch_key(KeyEventType::Down, key, modifiers, false)?;
            return document.dispatch_key(KeyEventType::Up, key, modifiers, false);
        }
        let id = text(argument);
        let element = page.borrow().element(id);
        let pointer = |kind, button, count| Self::pointer(page, kind, id, button, count, modifiers);
        let presses = match name {
            "click" | "right_click" => 1,
            "double_click" => 2,
            "triple_click" => 3,
            _ => 0,
        };
        if presses > 0 {
            let button = if name == "right_click" {
                MouseButton::Secondary
            } else {
                MouseButton::Main
            };
            pointer(PointerInputKind::Move, MouseButton::Main, 0);
            for count in 1..=presses {
                pointer(PointerInputKind::Down, button, count);
                pointer(PointerInputKind::Up, button, count);
            }
            return Ok(());
        }
        match name {
            "move" => pointer(PointerInputKind::Move, MouseButton::Main, 0),
            "press" => {
                page.borrow_mut().pressed = true;
                pointer(PointerInputKind::Down, MouseButton::Main, 1);
            }
            "release" => {
                page.borrow_mut().pressed = false;
                pointer(PointerInputKind::Up, MouseButton::Main, 1);
            }
            "click()" => element.click()?,
            "dispatch_click" => {
                element.dispatch_click_event()?;
            }
            "focus" => element.focus()?,
            "blur" => element.blur()?,
            "remove" => element.detach()?,
            "request_submit" => {
                let submitter = operation[2].as_str().map(|id| page.borrow().element(id));
                element.request_submit(submitter.as_ref())?;
            }
            "reset" => element.reset()?,
            "show" => element.show()?,
            "show_modal" => element.show_modal()?,
            "set_value" => element.set_control_value(text(&operation[2]))?,
            "set_indeterminate" => {
                element.set_indeterminate(operation[2].as_bool().unwrap())?;
            }
            "set_attribute" => element.set_attribute(text(&operation[2]), text(&operation[3]))?,
            "remove_attribute" => {
                element.remove_attribute(text(&operation[2]))?;
            }
            other => panic!("unknown operation {other}"),
        }
        Ok(())
    }

    /// The parts of a step's record, as [`expected_parts`] reads them.
    fn parts(&self, error: Option<&str>) -> BTreeMap<&'static str, Value> {
        let matching = |matches: &dyn Fn(&Element) -> bool| {
            Value::from(
                self.elements
                    .iter()
                    .filter(|(_, element)| element.is_connected().unwrap() && matches(element))
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>(),
            )
        };
        let focus = self
            .elements
            .iter()
            .find(|(_, element)| element.has_focus().unwrap())
            .map(|(id, _)| id.as_str());
        let mut controls = Map::new();
        for (id, element) in &self.elements {
            if let Some(state) = control(element) {
                controls.insert(id.clone(), state);
            }
        }
        BTreeMap::from([
            ("events", Value::from(self.events.take())),
            ("focus", json!(focus)),
            (
                "focus_visible",
                matching(&|element| element.computed_style().unwrap().flex_shrink == 7.0),
            ),
            (
                "hover",
                matching(&|element| {
                    let hovered = element.computed_style().unwrap().order == 7;
                    assert_eq!(hovered, element.is_hovered().unwrap());
                    hovered
                }),
            ),
            (
                "active",
                matching(&|element| {
                    let active = element.computed_style().unwrap().flex_grow == 7.0;
                    assert_eq!(active, element.is_active().unwrap());
                    active
                }),
            ),
            ("controls", Value::from(controls)),
            ("error", json!(error)),
        ])
    }
}

/// The live state of a control, as the capture reads it.
fn control(element: &Element) -> Option<Value> {
    let name = element.local_name().unwrap().unwrap();
    let kind = attribute(element, "type").unwrap_or_default();
    match name.as_str() {
        "input" if ["checkbox", "radio"].contains(&kind.as_str()) => {
            let checked = element.is_checked().unwrap();
            Some(if element.is_indeterminate().unwrap() {
                json!({"checked": checked, "indeterminate": true})
            } else {
                json!({"checked": checked})
            })
        }
        "input" | "textarea" | "select" => {
            Some(json!({"value": element.control_value().unwrap().unwrap()}))
        }
        "dialog" => Some(json!({
            "open": attribute(element, "open").is_some(),
            "returnValue": element.return_value().unwrap(),
        })),
        "details" => Some(json!({"open": attribute(element, "open").is_some()})),
        _ => None,
    }
}

/// The compared fields of an event. The capture has more: a button, and the
/// `pointerId` and `pointerType` of a click.
fn record(event: &Event, id: &str) -> Value {
    let kind = event.event_type.as_str();
    let mut fields = Map::new();
    if ["mousedown", "mouseup", "click", "dblclick", "auxclick"].contains(&kind) {
        let shift = event.modifiers as u32 & Modifiers::SHIFT.bits() != 0;
        let detail = event.mouse_info().map_or(0, |info| info.detail);
        fields.insert("detail".into(), json!(detail));
        fields.insert("x".into(), json!(f64::from(event.mouse_x)));
        fields.insert("y".into(), json!(f64::from(event.mouse_y)));
        fields.insert("shift".into(), json!(shift));
    }
    if kind == "submit" {
        let submitter = event
            .submitter()
            .map(|submitter| attribute(&submitter, "id").unwrap());
        fields.insert("submitter".into(), json!(submitter));
    } else {
        assert!(event.submitter().is_none());
    }
    if ["submit", "reset", "click"].contains(&kind) {
        fields.insert("bubbles".into(), json!(event.bubbles()));
        fields.insert("cancelable".into(), json!(event.cancelable()));
    }
    if fields.is_empty() {
        json!([kind, id])
    } else {
        json!([kind, id, fields])
    }
}

fn expected_parts(record: &Value) -> BTreeMap<&'static str, Value> {
    let mut events = record["events"].clone();
    for event in events.as_array_mut().unwrap() {
        if let Some(fields) = event.get_mut(2).and_then(Value::as_object_mut) {
            for unused in ["button", "offset", "buttons", "pointer"] {
                fields.remove(unused);
            }
            for position in ["x", "y"] {
                if let Some(value) = fields.get_mut(position) {
                    *value = json!(value.as_f64().unwrap());
                }
            }
        }
    }
    BTreeMap::from([
        ("events", events),
        ("focus", record["focus"].clone()),
        ("focus_visible", record["focus_visible"].clone()),
        ("hover", record["hover"].clone()),
        ("active", record["active"].clone()),
        ("controls", record["controls"].clone()),
        ("error", record["error"].clone()),
    ])
}

/// The DOM exception that an error stands for.
fn exception(error: &Error) -> &'static str {
    match error {
        Error::InvalidArgument("the submitter is not a submit button") => "TypeError",
        Error::InvalidState("the submitter belongs to another form or to none") => "NotFoundError",
        other => panic!("unexpected error {other:?}"),
    }
}

#[test]
fn forms_and_labels_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut known: BTreeMap<&str, Value> = BTreeMap::new();
    for (key, div) in KNOWN_DIFFERENCES.iter().flat_map(|(_, parts)| *parts) {
        let listed_before = known.insert(key, serde_json::from_str(div).unwrap());
        assert!(listed_before.is_none(), "{key} is listed twice");
    }
    let mut differing = BTreeSet::new();
    let mut compared = 0;
    let mut report = String::new();
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        let page = Page::new(scenario);
        page.borrow().document.begin_frame(0.0).unwrap();
        let steps = scenario["steps"].as_array().unwrap();
        let records = scenario["records"].as_array().unwrap();
        assert_eq!(steps.len(), records.len(), "{name}");
        for (index, (step, record)) in steps.iter().zip(records).enumerate() {
            let result = Page::run(&page, step);
            let error = result.as_ref().err().map(exception);
            page.borrow()
                .document
                .begin_frame(16.0 * (index + 1) as f64)
                .unwrap();
            let actual = page.borrow().parts(error);
            for (part, expected) in expected_parts(record) {
                compared += 1;
                if actual[part] != expected {
                    let key = format!("{name}/{index}/{part}");
                    let listed = known.get(key.as_str());
                    if listed != Some(&actual[part]) {
                        report += &format!(
                            "{key} {step}\n  chromium {expected}\n  div      {}\n",
                            actual[part]
                        );
                        if let Some(listed) = listed {
                            report += &format!("  listed   {listed}\n");
                        }
                    }
                    differing.insert(key);
                }
            }
        }
        assert!(!page.borrow().pressed, "{name} leaves a button pressed");
    }
    assert!(report.is_empty(), "{report}");
    let stale: Vec<_> = known
        .keys()
        .filter(|key| !differing.contains(**key))
        .collect();
    assert!(stale.is_empty(), "no longer different: {stale:?}");
    assert!(compared > 1500, "only {compared} parts were compared");
}

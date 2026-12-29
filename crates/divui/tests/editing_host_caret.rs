//! Where focus puts the caret of an editing host, against pinned Chromium 147
//! (`editing-host-focus-v1/caret-linux.json`, written by
//! `tools/qualification/capture_editing_host_caret_oracle.py`). Paths lead
//! from the body. The recording counts UTF-16 units, and its texts are ASCII.

use div::prelude::*;
use div::{Key, KeyEventType, Modifiers, StylePreset};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/editing-host-focus-v1/caret-linux.json");

struct Page {
    document: Document,
    ids: BTreeMap<String, Element>,
}

impl Page {
    fn new(children: &Value) -> Self {
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
        )
        .unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let mut page = Self {
            document: document.clone(),
            ids: BTreeMap::new(),
        };
        let editable = json!({"id": "host", "contenteditable": "true"});
        let other = json!({"id": "other", "contenteditable": "true"});
        for spec in [
            json!(["p", ["static"], {"id": "text"}]),
            json!(["button", ["before"], {"id": "before"}]),
            json!(["div", children, editable]),
            json!(["div", ["else"], other]),
            json!(["button", ["after"], {"id": "after"}]),
        ] {
            page.append(&document.body(), &spec);
        }
        page
    }

    fn append(&mut self, parent: &Element, spec: &Value) {
        if let Some(text) = spec.as_str() {
            parent.append_text_node(text).unwrap();
            return;
        }
        let element = Element::create(&self.document, spec[0].as_str().unwrap()).unwrap();
        for (name, value) in spec[2].as_object().into_iter().flatten() {
            let value = value.as_str().unwrap();
            element.set_attribute(name, value).unwrap();
            if name == "id" {
                self.ids.insert(value.to_owned(), element.clone());
            }
        }
        parent.append_child(&element).unwrap();
        for child in spec[1].as_array().unwrap() {
            self.append(&element, child);
        }
    }

    fn at(&self, path: &Value) -> Node {
        path.as_array()
            .unwrap()
            .iter()
            .fold(self.document.body().into(), |node: Node, index| {
                node.child_nodes().unwrap()[index.as_u64().unwrap() as usize].clone()
            })
    }

    fn step(&self, step: &Value) {
        let name = step[1].as_str();
        match step[0].as_str().unwrap() {
            // A link or a host in a host takes no focus.
            "focus" => drop(self.ids[name.unwrap()].focus()),
            "blur" => self.ids[name.unwrap()].blur().unwrap(),
            "clear" => self.document.selection().clear().unwrap(),
            "select" => {
                let offset = |index: usize| step[index].as_u64().unwrap() as usize;
                let (anchor, focus) = (self.at(&step[1]), self.at(&step[3]));
                self.document
                    .selection()
                    .set_base_and_extent(&anchor, offset(2), &focus, offset(4))
                    .unwrap();
            }
            _ => {
                let (key, modifiers) = match name.unwrap() {
                    "Tab" => (Key::Tab, Modifiers::NONE),
                    "Shift+Tab" => (Key::Tab, Modifiers::SHIFT),
                    text => {
                        self.document.dispatch_text_input(text).unwrap();
                        return;
                    }
                };
                for kind in [KeyEventType::Down, KeyEventType::Up] {
                    self.document
                        .dispatch_key(kind, key, modifiers, false)
                        .unwrap();
                }
            }
        }
    }
}

fn selected(document: &Document) -> Value {
    let body: Node = document.body().into();
    let encode = |point: div::SelectionPoint| {
        let (mut node, mut path) = (point.node, Vec::new());
        while !node.is_same_node(&body).unwrap() {
            let parent = node.parent().unwrap().unwrap();
            let children = parent.child_nodes().unwrap();
            path.insert(
                0,
                children
                    .iter()
                    .position(|child| node.is_same_node(child).unwrap())
                    .unwrap(),
            );
            node = parent.into();
        }
        json!([path, point.offset])
    };
    let selection = document.selection();
    match (selection.anchor().unwrap(), selection.focus().unwrap()) {
        (Some(anchor), Some(focus)) => json!([encode(anchor), encode(focus)]),
        _ => Value::Null,
    }
}

/// Chrome puts the caret into the text of a button that stands first in the
/// host, and types there. Div keeps it in front of the button, where it edits.
const BUTTON: &str = "button";

/// The other cases that are known to differ.
const GAPS: [&str; 5] = [
    // Chrome types nothing while an empty paragraph is all there is.
    "blank-type",
    // Shift+Tab reaches the field in the host. The recording has the
    // selection around the field, and Div has none.
    "field-back",
    // Typing leaves the white space that does not show.
    "indent-type",
    "space-type",
    // A script selects a text elsewhere while the host has the focus. Chrome
    // then types nothing, and Div types at the start of the host.
    "text-away",
];

#[test]
fn focus_puts_the_caret_where_chromium_does() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut different = Vec::new();
    let (mut buttons, mut gaps) = (0, Vec::new());
    for (name, case) in oracle["cases"].as_object().unwrap() {
        let host = case[0].as_str().unwrap();
        let page = Page::new(&oracle["hosts"][host]);
        let seen = Rc::new(RefCell::new(Value::Null));
        let (event, document) = (seen.clone(), page.document.clone());
        page.ids["host"]
            .on("focus", move |_| {
                *event.borrow_mut() = selected(&document);
            })
            .unwrap();
        for (index, step) in case[1].as_array().unwrap().iter().enumerate() {
            page.step(step);
            page.document.update_all().unwrap();
            let focused = page
                .ids
                .iter()
                .find(|(_, element)| element.has_focus().unwrap())
                .map(|(id, _)| id.as_str());
            let ours = json!([
                selected(&page.document),
                focused,
                seen.replace(Value::Null),
                page.ids["host"].text_content().unwrap()
            ]);
            if ours != case[2][index] {
                if host == BUTTON {
                    buttons += 1;
                } else if GAPS.contains(&name.as_str()) {
                    gaps.push(name.as_str());
                } else {
                    different.push(format!(
                        "{name} {step}\n    div {ours}\n chrome {}",
                        case[2][index]
                    ));
                }
                break;
            }
        }
    }
    assert!(
        different.is_empty(),
        "{} differ:\n{}",
        different.len(),
        different.join("\n")
    );
    assert_eq!(buttons, 9, "cases with a button first in the host");
    assert_eq!(gaps, GAPS);
}

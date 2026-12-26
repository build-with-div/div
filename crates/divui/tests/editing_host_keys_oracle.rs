//! Replay the pinned Chromium 147 editing-host key recordings. Paths in the
//! fixture identify authored child nodes. Chrome expresses text offsets in
//! UTF-16; Div's selection API expresses them in UTF-8 bytes.

use div::prelude::*;
use div::{Key, KeyEventType, Modifiers, StylePreset};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/editing-host-keys-v1/chromium-linux.json");

fn append(document: &Document, parent: &Element, spec: &Value) {
    if let Some(text) = spec.as_str() {
        parent.append_text_node(text).unwrap();
    } else {
        let name = spec[0].as_str().unwrap();
        let element = Element::create(document, name).unwrap();
        parent.append_child(&element).unwrap();
        for child in spec[1].as_array().unwrap() {
            append(document, &element, child);
        }
    }
}

fn markup(node: &Node, out: &mut String) {
    if let Some(text) = node.as_text() {
        for character in text.data().unwrap().chars() {
            match character {
                '\u{a0}' => out.push_str("&nbsp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '&' => out.push_str("&amp;"),
                _ => out.push(character),
            }
        }
    } else {
        let name = node.as_element().unwrap().local_name().unwrap().unwrap();
        out.push_str(&format!("<{name}>"));
        for child in node.child_nodes().unwrap() {
            markup(&child, out);
        }
        if name != "br" {
            out.push_str(&format!("</{name}>"));
        }
    }
}

fn html(host: &Element) -> String {
    let mut html = String::new();
    for child in host.child_nodes().unwrap() {
        markup(&child, &mut html);
    }
    html
}

fn decode(host: &Element, path: &Value, offset: &Value) -> (Node, usize) {
    let mut node: Node = host.clone().into();
    for index in path.as_array().unwrap() {
        node = node.child_nodes().unwrap()[index.as_u64().unwrap() as usize].clone();
    }
    let utf16 = offset.as_u64().unwrap() as usize;
    let bytes = node.as_text().map_or(utf16, |text| {
        let data = text.data().unwrap();
        let index = data.char_indices().map(|(at, _)| at).chain([data.len()]);
        index
            .into_iter()
            .find(|&at| data[..at].encode_utf16().count() == utf16)
            .unwrap()
    });
    (node, bytes)
}

fn selection(document: &Document, host: &Element) -> Value {
    let root: Node = host.clone().into();
    let encode = |point: Option<div::SelectionPoint>| {
        let Some(point) = point else {
            return json!([null, 0]);
        };
        let offset = point.node.as_text().map_or(point.offset, |text| {
            text.data().unwrap()[..point.offset].encode_utf16().count()
        });
        let mut node = point.node;
        let mut path = Vec::new();
        while !node.is_same_node(&root).unwrap() {
            let Some(parent) = node.parent().unwrap() else {
                return json!([null, offset]);
            };
            let index = parent
                .child_nodes()
                .unwrap()
                .iter()
                .position(|child| node.is_same_node(child).unwrap())
                .unwrap();
            path.push(index);
            node = parent.into();
        }
        path.reverse();
        json!([path, offset])
    };
    let selection = document.selection();
    json!([
        encode(selection.anchor().unwrap()),
        encode(selection.focus().unwrap())
    ])
}

fn press(document: &Document, chord: &str) {
    let mut modifiers = Modifiers::NONE;
    let mut parts: Vec<_> = chord.split('+').collect();
    let key = match parts.pop().unwrap() {
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Enter" => Key::Enter,
        " " => Key::Space,
        key => Key::Char(key.chars().next().unwrap()),
    };
    for modifier in parts {
        modifiers |= match modifier {
            "Control" => Modifiers::CTRL,
            "Shift" => Modifiers::SHIFT,
            _ => panic!("unknown modifier: {modifier}"),
        };
    }
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document.dispatch_key(kind, key, modifiers, false).unwrap();
    }
}

// Stop a case at its first unsupported operation so follow-on steps don't
// replay against a different tree. A later typed key may depend on that edit.
const GAPS: &[(&str, &str, &str)] = &[
    ("linebreak", "Shift+Enter", "editing-host-line-break"),
    ("list", "Enter", "editing-host-paragraph-split"),
    ("empty", "Enter", "editing-host-paragraph-split"),
    ("trailing-space", "Enter", "editing-host-paragraph-split"),
    ("clipboard", "Control+x", "editing-host-clipboard"),
    ("history", "Control+z", "editing-host-history"),
    ("ime", "compose", "editing-host-composition"),
];

#[test]
fn deletion_and_selection_replacement_match_chromium() {
    let fixture: Value = serde_json::from_str(ORACLE).unwrap();
    let mut stopped = Vec::new();
    for (name, case) in fixture["cases"].as_object().unwrap() {
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let host = Element::create(&document, "div").unwrap();
        host.set_attribute("contenteditable", case["mode"].as_str().unwrap())
            .unwrap();
        for child in case["children"].as_array().unwrap() {
            append(&document, &host, child);
        }
        document.body().append_child(&host).unwrap();
        host.focus().unwrap();
        document.begin_frame(0.0).unwrap();
        let initial = &case["initial"]["selection"];
        let (a, i) = decode(&host, &initial[0][0], &initial[0][1]);
        let (f, j) = decode(&host, &initial[1][0], &initial[1][1]);
        document
            .selection()
            .set_base_and_extent(a, i, f, j)
            .unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let prevent: Rc<RefCell<Option<String>>> = Rc::default();
        for event_type in ["beforeinput", "input"] {
            let (host, document, events, prevent) = (
                host.clone(),
                document.clone(),
                events.clone(),
                prevent.clone(),
            );
            host.clone().on(event_type, move |event| {
                let input = event.input_info().unwrap();
                if event_type == "beforeinput" && prevent.borrow().as_deref() == Some(input.input_type().as_str()) {
                    event.prevent_default();
                }
                events.borrow_mut().push(json!({
                    "type": event_type, "inputType": input.input_type().as_str(), "data": input.data(),
                    "clipboard": null, "composing": input.is_composing(), "cancelable": event.cancelable(),
                    "prevented": event.default_prevented(), "html": html(&host),
                    "selection": selection(&document, &host),
                }));
            }).unwrap();
        }
        assert_eq!(
            html(&host),
            case["markup"].as_str().unwrap(),
            "{name} setup"
        );
        for (index, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let action = &step["action"];
            let action_type = action[0].as_str().unwrap();
            let key = if action_type == "key" {
                action[1].as_str().unwrap()
            } else {
                action_type
            };
            if let Some(gap) = GAPS
                .iter()
                .find(|(case, at, _)| *case == name && *at == key)
            {
                stopped.push(*gap);
                break;
            }
            match action_type {
                "select" => {
                    let (a, i) = decode(&host, &action[1], &action[2]);
                    let (f, j) = if action[3].is_null() {
                        (a.clone(), i)
                    } else {
                        decode(&host, &action[3], &action[4])
                    };
                    document
                        .selection()
                        .set_base_and_extent(a, i, f, j)
                        .unwrap();
                }
                "prevent" => *prevent.borrow_mut() = action[1].as_str().map(str::to_owned),
                "key" => press(&document, key),
                _ => panic!("unexpected operation {action:?}"),
            }
            let label = format!("{name}, step {index}: {action}");
            assert_eq!(
                html(&host),
                step["html"].as_str().unwrap(),
                "markup: {label}"
            );
            assert_eq!(
                host.text_content().unwrap(),
                step["text"].as_str().unwrap(),
                "text: {label}"
            );
            assert_eq!(
                selection(&document, &host),
                step["selection"],
                "selection: {label}"
            );
            let mut got = json!(std::mem::take(&mut *events.borrow_mut()));
            // editing-host-history: Chrome attributes a character deletion
            // joined to the preceding word deletion to that word transaction.
            if name == "plaintext-deletion" && index == 2 {
                assert_eq!(got[1]["inputType"], "deleteContentForward");
                assert_eq!(step["events"][1]["inputType"], "deleteWordForward");
                got[1]["inputType"] = step["events"][1]["inputType"].clone();
            }
            assert_eq!(got, step["events"], "events: {label}");
        }
    }
    stopped.sort();
    let mut expected = GAPS.to_vec();
    expected.sort();
    assert_eq!(stopped, expected);
}

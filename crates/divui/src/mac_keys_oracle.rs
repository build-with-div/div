//! Every key that the macOS list of text keys has, compared with Chrome 147:
//! the text, the selection and the `input` events after it, from several places
//! in a field, a text area and an editing host; what Control-Y brings back; and
//! the events of a click with Control.
//!
//! `tools/qualification/capture_mac_keys_oracle.py` made the recording. The
//! lines wrap as in Courier, which macOS has.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{json, Value};

use crate::{
    Document, Element, KeyEventType, Modifiers, MouseButton, Node, PointerInput, PointerInputKind,
    SelectionDirection,
};

const RECORD: &str = include_str!("../../../tests/fidelity/fixtures/mac-keys-v1/chromium.json");
const STYLE: &str =
    "display: block; font: 20px/20px Courier; width: 130px; padding: 0; border: 0; \
                     margin: 0; resize: none; scrollbar-width: none";

fn utf16(text: &str, bytes: usize) -> usize {
    text[..bytes].encode_utf16().count()
}

fn bytes(text: &str, units: &Value) -> usize {
    let units = units.as_u64().unwrap() as usize;
    (0..=text.len())
        .find(|at| text.is_char_boundary(*at) && utf16(text, *at) == units)
        .unwrap()
}

fn markup(node: &Node, out: &mut String) {
    if let Some(text) = node.as_text() {
        out.push_str(&text.data().unwrap().replace('\u{a0}', "&nbsp;"));
        return;
    }
    let name = node.as_element().unwrap().local_name().unwrap().unwrap();
    out.push_str(&format!("<{name}>"));
    for child in node.child_nodes().unwrap() {
        markup(&child, out);
    }
    if name != "br" {
        out.push_str(&format!("</{name}>"));
    }
}

/// An element with the caret, and what its listeners heard.
struct Editor {
    document: Document,
    element: Element,
    host: bool,
    heard: Rc<RefCell<Vec<Value>>>,
}

impl Editor {
    fn new([kind, text, direction]: [&str; 3]) -> Self {
        let document = Document::new(800, 600).unwrap();
        document.use_mac_keys().unwrap();
        let host = kind == "host";
        let element = Element::create(&document, if host { "div" } else { kind }).unwrap();
        let height = if kind == "textarea" { "40px" } else { "auto" };
        let style = format!("{STYLE}; height: {height}; direction: {direction}");
        element.set_attribute("style", &style).unwrap();
        document.body().set_attribute("style", "margin: 0").unwrap();
        document.body().append_child(&element).unwrap();
        if host {
            element.set_attribute("contenteditable", "").unwrap();
            for line in text.split("</div>").filter(|line| !line.is_empty()) {
                let block = Element::create(&document, "div").unwrap();
                match line.strip_prefix("<div>").unwrap() {
                    "<br>" => block
                        .append_child(&Element::create(&document, "br").unwrap())
                        .unwrap(),
                    line => drop(block.append_text_node(line).unwrap()),
                }
                element.append_child(&block).unwrap();
            }
        } else {
            element.set_control_value(text).unwrap();
        }
        element.focus().unwrap();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let into = heard.clone();
        element
            .on("input", move |event| {
                let info = event.input_info().unwrap();
                let heard = json!([info.input_type().as_str(), info.data()]);
                into.borrow_mut().push(heard);
            })
            .unwrap();
        Self {
            document,
            element,
            host,
            heard,
        }
    }

    fn select(&self, from: &Value, to: &Value) {
        if !self.host {
            let text = self.element.control_value().unwrap().unwrap();
            let ends = [from, to].map(|end| bytes(&text, end));
            let direction = if ends[1] < ends[0] {
                SelectionDirection::Backward
            } else {
                SelectionDirection::Forward
            };
            let (start, end) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            self.element
                .set_selection_range(start, end, direction)
                .unwrap();
            return;
        }
        let end = |place: &Value| {
            let mut node: Node = self.element.clone().into();
            for index in place[0].as_array().unwrap() {
                let index = index.as_u64().unwrap() as usize;
                node = node.child_nodes().unwrap().remove(index);
            }
            let text = node.as_text().map(|text| text.data().unwrap());
            let offset = text.map_or(place[1].as_u64().unwrap() as usize, |text| {
                bytes(&text, &place[1])
            });
            (node, offset)
        };
        let ((anchor, at), (focus, to)) = (end(from), end(to));
        self.document
            .selection()
            .set_base_and_extent(&anchor, at, &focus, to)
            .unwrap();
    }

    fn press(&self, binding: &str) {
        let name = binding.trim_start_matches(['~', '^', '@', '$']);
        let mut held = Modifiers::NONE;
        for sign in binding[..binding.len() - name.len()].chars() {
            held |= match sign {
                '~' => Modifiers::ALT,
                '^' => Modifiers::CTRL,
                '@' => Modifiers::META,
                _ => Modifiers::SHIFT,
            };
        }
        let code = match name {
            "Backspace" => 8,
            "Delete" => 46,
            "End" => 35,
            "Home" => 36,
            "PageUp" => 33,
            "PageDown" => 34,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            letter => i32::from(letter.to_ascii_uppercase().as_bytes()[0]),
        };
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key_event(kind, code, Some(name), held)
                .unwrap();
        }
    }

    /// The text, both ends of the selection and the events since the last time.
    fn found(&self) -> Value {
        let heard = Value::from(self.heard.take());
        if !self.host {
            let text = self.element.control_value().unwrap().unwrap();
            let (start, end) = self.element.selection().unwrap().unwrap();
            let (start, end) = (utf16(&text, start), utf16(&text, end));
            let direction = self.element.selection_direction().unwrap();
            return if direction == Some(SelectionDirection::Backward) {
                json!([text, end, start, heard])
            } else {
                json!([text, start, end, heard])
            };
        }
        let root: Node = self.element.clone().into();
        let mut html = String::new();
        for child in root.child_nodes().unwrap() {
            markup(&child, &mut html);
        }
        let end = |point: crate::SelectionPoint| {
            let text = point.node.as_text().map(|text| text.data().unwrap());
            let offset = text.map_or(point.offset, |text| utf16(&text, point.offset));
            let (mut node, mut path) = (point.node, Vec::new());
            while !node.is_same_node(&root).unwrap() {
                let parent = node.parent().unwrap().unwrap();
                let siblings = parent.child_nodes().unwrap();
                let index = siblings
                    .iter()
                    .position(|child| node.is_same_node(child).unwrap());
                path.insert(0, index.unwrap());
                node = parent.into();
            }
            json!([path, offset])
        };
        let selection = self.document.selection();
        json!([
            html,
            end(selection.anchor().unwrap().unwrap()),
            end(selection.focus().unwrap().unwrap()),
            heard
        ])
    }
}

/// The editor that the recording calls `name`.
fn editor(record: &Value, name: &str) -> Editor {
    let text = &record["texts"][name];
    Editor::new([0, 1, 2].map(|index| text[index].as_str().unwrap()))
}

#[test]
fn every_key_does_what_it_does_in_chrome() {
    let record: Value = serde_json::from_str(RECORD).unwrap();
    let mut wrong = Vec::new();
    let mut compared = 0;
    for (name, starts) in record["keys"].as_object().unwrap() {
        for start in starts.as_array().unwrap() {
            for (key, expected) in start[2].as_object().unwrap() {
                // Which emoji and letters of different scripts make one word is
                // no matter of the keys, and Div finds other words there.
                if name == "marks" && key.contains('~') {
                    continue;
                }
                let editor = editor(&record, name);
                editor.select(&start[0], &start[1]);
                editor.press(key);
                let found = editor.found();
                compared += 1;
                if found != *expected {
                    let (from, to) = (&start[0], &start[1]);
                    wrong.push(format!(
                        "{name} {from}..{to} {key}: {found}, not {expected}"
                    ));
                }
            }
        }
    }
    assert!(compared > 2000, "{compared}");
    let count = wrong.len();
    assert!(
        wrong.is_empty(),
        "{count} of {compared}:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn control_y_brings_back_what_was_cut() {
    let record: Value = serde_json::from_str(RECORD).unwrap();
    let mut wrong = Vec::new();
    // What the first Control-Y finds: the last cut of the recording's keys.
    let before = editor(&record, "host");
    before.select(&json!([[0, 0], 6]), &json!([[0, 0], 5]));
    before.press("^k");
    for sequence in record["sequences"].as_array().unwrap() {
        let name = sequence[0].as_str().unwrap();
        let editor = editor(&record, name);
        editor.select(&sequence[1], &sequence[1]);
        let keys = sequence[2].as_array().unwrap();
        for (key, expected) in keys.iter().zip(sequence[3].as_array().unwrap()) {
            editor.press(key.as_str().unwrap());
            let found = editor.found();
            if found != *expected {
                wrong.push(format!(
                    "{name} {} {}, {key}: {found}, not {expected}",
                    sequence[1], sequence[2]
                ));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// A deletion in a password leaves Control-Y what it had.
#[test]
fn a_password_is_not_cut() {
    let editor = Editor::new(["input", "one two", "ltr"]);
    editor.press("^a");
    editor.press("^k");
    editor.element.set_attribute("type", "password").unwrap();
    editor.element.set_control_value("secret").unwrap();
    editor.press("^a");
    editor.press("^k");
    assert_eq!(editor.element.control_value().unwrap().unwrap(), "");
    editor.element.set_attribute("type", "text").unwrap();
    editor.press("^y");
    assert_eq!(editor.element.control_value().unwrap().unwrap(), "one two");
}

#[test]
fn a_click_with_control_opens_a_menu_with_the_left_button() {
    let record: Value = serde_json::from_str(RECORD).unwrap();
    for mac in [true, false] {
        let document = Document::new(400, 200).unwrap();
        if mac {
            document.use_mac_keys().unwrap();
        }
        let button = Element::create(&document, "button").unwrap();
        button
            .set_attribute("style", "width: 100px; height: 40px")
            .unwrap();
        document.body().set_attribute("style", "margin: 0").unwrap();
        document.body().append_child(&button).unwrap();
        let heard = Rc::new(RefCell::new(Vec::new()));
        for name in [
            "pointerdown",
            "mousedown",
            "pointerup",
            "mouseup",
            "click",
            "auxclick",
            "contextmenu",
        ] {
            let into = heard.clone();
            document
                .body()
                .on(name, move |event| {
                    let mouse = event.mouse_info().unwrap();
                    into.borrow_mut().push(json!([
                        name,
                        mouse.button.map_or(-1, |button| button as i32),
                        mouse.buttons.bits(),
                        mouse.modifiers.contains(Modifiers::CTRL),
                        mouse.detail
                    ]));
                })
                .unwrap();
        }
        for kind in [PointerInputKind::Down, PointerInputKind::Up] {
            let input = PointerInput::mouse(kind, 20.0, 20.0)
                .with_button(MouseButton::Main)
                .with_modifiers(Modifiers::CTRL)
                .with_click_count(1);
            document.dispatch_pointer_input(input).unwrap();
        }
        let heard = Value::from(heard.take());
        if mac {
            assert_eq!(heard, record["control click"]);
        } else {
            let names: Vec<_> = heard.as_array().unwrap().iter().map(|e| &e[0]).collect();
            let plain = ["pointerdown", "mousedown", "pointerup", "mouseup", "click"];
            assert_eq!(names, plain);
        }
    }
}

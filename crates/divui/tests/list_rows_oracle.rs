//! Rows that sit straight in their list, beside the empty text nodes that
//! keep the place of a `For` or a `Show`, against pinned Chromium 147.
//!
//! `tools/qualification/capture_list_rows_oracle.py` records which rows match
//! structural selectors, where the boxes are with and without empty text
//! nodes, and what happens to the selection, the focus, a control's selection
//! and a scroll offset while rows move, come, go and change their text.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{Node, SelectionType};
use serde_json::{json, Value};
use std::cell::Cell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/list-rows-v1/chromium-linux.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

// A mark for each of the capture's selectors, on a property of its own.
div::stylesheet!(marks {
    ul > li { outline-width: 1px; outline-style: solid }
    li:first-child { margin-top: 1px }
    li:last-child { margin-bottom: 1px }
    li:only-child { margin-left: 1px }
    li:nth-child(odd) { margin-right: 1px }
    li:nth-last-child(2) { padding-left: 1px }
    li + li { padding-top: 1px }
    li ~ li { padding-bottom: 1px }
    li:first-of-type { padding-right: 1px }
    ul:empty { padding-top: 7px }
});

type Mark = (&'static str, fn(&ComputedStyle) -> bool);

fn one(length: &Length) -> bool {
    *length == Length::px(1.0)
}

const MARKS: [Mark; 9] = [
    ("ul > li", |style| *style.outline_width() > 0),
    ("li:first-child", |style| one(style.margin_top())),
    ("li:last-child", |style| one(style.margin_bottom())),
    ("li:only-child", |style| one(style.margin_left())),
    ("li:nth-child(odd)", |style| one(style.margin_right())),
    ("li:nth-last-child(2)", |style| one(style.padding_left())),
    ("li + li", |style| one(style.padding_top())),
    ("li ~ li", |style| one(style.padding_bottom())),
    ("li:first-of-type", |style| one(style.padding_right())),
];

/// The children come one at a time, so this also proves that each insertion
/// restyles what it changes.
#[test]
fn empty_text_nodes_count_for_no_selector() {
    for case in oracle()["selectors"].as_array().unwrap() {
        let document = Document::new(400, 300).unwrap();
        document.adopt_stylesheet(&marks::SHEET).unwrap();
        let list = Element::create(&document, "ul").unwrap();
        document.body().append_child(&list).unwrap();
        let mut rows = Vec::new();
        for kind in case["children"].as_array().unwrap() {
            if kind == "" {
                list.append_text_node("").unwrap();
            } else {
                let row = Element::create(&document, "li").unwrap();
                list.append_child(&row).unwrap();
                rows.push(row);
            }
        }
        for (selector, marked) in MARKS {
            let matched: Vec<bool> = rows
                .iter()
                .map(|row| marked(&row.computed_style().unwrap()))
                .collect();
            assert_eq!(
                json!(matched),
                case["matches"][selector],
                "{selector}: {case}"
            );
        }
        assert_eq!(
            json!(*list.computed_style().unwrap().padding_top() == Length::px(7.0)),
            case["matches"]["ul:empty"],
            "ul:empty: {case}"
        );
    }
}

fn boxes(container: &Value, marked: bool) -> Value {
    let document = Document::new(480, 320).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let text = |index: usize| container[index].as_str();
    let create = |tag: &str, style: Option<&str>| {
        let element = Element::create(&document, tag).unwrap();
        if let Some(style) = style {
            element.set_attribute("style", style).unwrap();
        }
        element
    };
    let outer = create(
        "div",
        Some("position: relative; width: 400px; line-height: 20px"),
    );
    let list = create(text(0).unwrap(), text(1));
    let mut parent = list.clone();
    if text(0) == Some("table") {
        parent = create("tbody", None);
        list.append_child(&parent).unwrap();
    }
    outer.append_child(&list).unwrap();
    if marked {
        parent.append_text_node("").unwrap();
    }
    let mut measured = vec![outer.clone(), list];
    if let Some(tag) = text(2) {
        for _ in 0..3 {
            let row = create(tag, text(3));
            if tag == "tr" {
                for _ in 0..2 {
                    row.append_child(&create("td", Some("width: 30px; padding: 0")))
                        .unwrap();
                    if marked {
                        row.append_text_node("").unwrap();
                    }
                }
            }
            parent.append_child(&row).unwrap();
            measured.push(row);
            if marked {
                parent.append_text_node("").unwrap();
            }
        }
    }
    body.append_child(&outer).unwrap();
    document.update_all().unwrap();
    Value::Array(
        measured
            .iter()
            .map(|element| {
                element
                    .bounding_rect()
                    .unwrap()
                    .map_or(json!([0.0, 0.0, 0.0, 0.0]), |rect| {
                        json!([rect.x, rect.y, rect.width, rect.height].map(f64::from))
                    })
            })
            .collect(),
    )
}

/// As numbers: the capture writes whole ones as integers.
fn numbers(boxes: &Value) -> Vec<Vec<f64>> {
    let row = |row: &Value| {
        row.as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect()
    };
    boxes.as_array().unwrap().iter().map(row).collect()
}

#[test]
fn empty_text_nodes_take_no_room() {
    let mut differences = Vec::new();
    for (name, case) in oracle()["layout"].as_object().unwrap() {
        for (kind, marked) in [("plain", false), ("marked", true)] {
            let actual = numbers(&boxes(&case["container"], marked));
            let expected = numbers(&case[kind]);
            if actual != expected {
                differences.push(format!(
                    "{name}, {kind}:\n  div    {actual:?}\n  chrome {expected:?}"
                ));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// The capture's text control: `value` set from script puts the caret last.
fn input(element: &Element) {
    element.set_attribute("value", "abcdef").unwrap();
    element.set_selection(6, 6).unwrap();
}

struct Page {
    document: Document,
    nodes: Vec<(String, Node)>,
    changes: Rc<Cell<u32>>,
}

impl Page {
    fn build(oracle: &Value) -> Self {
        let document = Document::new(480, 320).unwrap();
        let mut nodes: Vec<(String, Node)> = Vec::new();
        for entry in oracle["page"].as_array().unwrap() {
            let field = |index: usize| entry[index].as_str();
            let name = field(0).unwrap();
            let node = match field(1) {
                Some(tag) => {
                    let element = Element::create(&document, tag).unwrap();
                    match name {
                        "i1" => input(&element),
                        "scroller" => element
                            .set_attribute("style", "height: 20px; width: 80px; overflow: auto")
                            .unwrap(),
                        "tall" => element.set_attribute("style", "height: 300px").unwrap(),
                        _ => {}
                    }
                    Node::from(element)
                }
                None => document.create_text_node(field(3).unwrap()).unwrap().into(),
            };
            if let Some(parent) = field(2) {
                let parent = if parent == "body" {
                    document.body()
                } else {
                    let (_, parent) = nodes.iter().find(|(name, _)| name == parent).unwrap();
                    parent.as_element().unwrap().clone()
                };
                parent.append_node(&node).unwrap();
            }
            nodes.push((name.to_owned(), node));
        }
        let changes = Rc::new(Cell::new(0));
        let seen = changes.clone();
        document
            .on("selectionchange", move |_| seen.set(seen.get() + 1))
            .unwrap();
        let page = Self {
            document,
            nodes,
            changes,
        };
        page.frame();
        page.changes.set(0);
        page
    }

    fn frame(&self) {
        for _ in 0..2 {
            let time = self.document.get_time().unwrap();
            self.document.begin_frame(time + 16.0).unwrap();
        }
    }

    fn node(&self, name: &Value) -> Node {
        let name = name.as_str().unwrap();
        let (_, node) = self.nodes.iter().find(|(known, _)| known == name).unwrap();
        node.clone()
    }

    fn element(&self, name: &Value) -> Element {
        self.node(name).as_element().unwrap().clone()
    }

    fn name(&self, node: &Node) -> Value {
        let known = self
            .nodes
            .iter()
            .find(|(_, known)| known.is_same_node(node).unwrap());
        known.map_or(json!("body"), |(name, _)| json!(name))
    }

    fn step(&self, step: &Value) {
        let child = |index: usize| (!step[index].is_null()).then(|| self.node(&step[index]));
        let number = |index: usize| step[index].as_u64().unwrap() as usize;
        match step[0].as_str().unwrap() {
            "select" => self.document.selection().set_base_and_extent(
                self.node(&step[1]),
                number(2),
                self.node(&step[3]),
                number(4),
            ),
            "move" => self
                .element(&step[1])
                .move_before(self.node(&step[2]), child(3).as_ref()),
            "insert" => self
                .element(&step[1])
                .insert_node_before(self.node(&step[2]), child(3).as_ref()),
            "remove" => self.node(&step[1]).detach(),
            "data" => self
                .node(&step[1])
                .as_text()
                .unwrap()
                .set_data(step[2].as_str().unwrap()),
            "focus" => self.element(&step[1]).focus(),
            "control" => self.element(&step[1]).set_selection(number(2), number(3)),
            "scroll" => self
                .element(&step[1])
                .scroll_to(0.0, step[2].as_f64().unwrap()),
            "frame" => {
                self.frame();
                Ok(())
            }
            other => panic!("unknown step {other}"),
        }
        .unwrap();
    }

    fn record(&self, framed: bool) -> Value {
        let selection = self.document.selection();
        let point = |point: Option<div::SelectionPoint>| match point {
            Some(point) => json!([self.name(&point.node), point.offset]),
            None => json!([null, 0]),
        };
        let control = self.element(&json!("i1")).selection().unwrap().unwrap();
        let children = self.element(&json!("list")).child_nodes().unwrap();
        let active = self.document.focused_element().unwrap();
        let mut record = json!({
            "list": children.iter().map(|node| self.name(node)).collect::<Vec<_>>(),
            "anchor": point(selection.anchor().unwrap()),
            "focus": point(selection.focus().unwrap()),
            "type": match selection.selection_type().unwrap() {
                SelectionType::None => "None",
                SelectionType::Caret => "Caret",
                SelectionType::Range => "Range",
            },
            "text": selection.text().unwrap(),
            "active": active.map_or(json!("body"), |element| self.name(&element.into())),
            "control": [control.0, control.1],
            "scroll": self.element(&json!("scroller")).scroll_top().unwrap() as i64,
        });
        if framed {
            record["changes"] = json!(self.changes.take());
        }
        record
    }
}

/// While a text control has the focus, Chromium's `Selection` stands before
/// the control in its parent. Div keeps the two apart and reports none for
/// the page, so only the control's own selection is compared.
const IN_A_CONTROL: [&str; 1] = ["control_in_a_moved_row"];

/// A named gap. When a row is inserted before an end of the selection that
/// stands between rows, Chromium moves `anchorOffset` and `focusOffset` with
/// the rows (DOM §4.2.3, insert), but the text it shows as selected and
/// returns from `toString()` keeps the old index, and with it the order of the
/// ends. Div's selection is one thing and follows the standard. The fields
/// differ from the step given here on.
const STALE_AFTER_INSERTION: [(&str, usize, &[&str]); 2] = [
    ("focus_row_moves", 2, &["anchor", "focus", "text"]),
    ("offsets_of_the_list", 2, &["text"]),
];

#[test]
fn rows_that_move_come_and_go_keep_what_chromium_keeps() {
    let oracle = oracle();
    let mut differences = Vec::new();
    for (scenario, steps) in oracle["selection"].as_object().unwrap() {
        let page = Page::build(&oracle);
        for (index, entry) in steps.as_array().unwrap().iter().enumerate() {
            let (step, mut expected) = (&entry[0], entry[1].clone());
            page.step(step);
            let mut actual = page.record(step[0] == "frame");
            if IN_A_CONTROL.contains(&scenario.as_str()) {
                for record in [&mut expected, &mut actual] {
                    for page_field in ["anchor", "focus", "type", "text", "changes"] {
                        record.as_object_mut().unwrap().remove(page_field);
                    }
                }
            }
            for (name, from, fields) in STALE_AFTER_INSERTION {
                if name == scenario && index >= from {
                    if index == from {
                        assert_ne!(actual["text"], expected["text"], "{name} has no gap");
                    }
                    for field in fields {
                        actual[field] = expected[field].clone();
                    }
                }
            }
            if actual != expected {
                differences.push(format!(
                    "{scenario}, step {index}: {step}\n  div    {actual}\n  chrome {expected}"
                ));
                break;
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

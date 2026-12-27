//! The `dialog-focus-v1` oracle replayed through the engine.
//!
//! `tools/qualification/capture_dialog_focus_oracle.py` recorded which element
//! pinned Chromium 147 focuses when a `dialog` opens
//! (`tests/fidelity/fixtures/dialog-focus-v1/chromium-linux.json`). This test
//! builds every recorded page in the engine from the fixture's own markup,
//! with the page's style sheet as `style` attributes, opens the dialogs with
//! the engine's dialog methods and compares the focused element after each
//! call, exactly, for every case in the fixture.

#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::BTreeMap;

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle};
use div_geometry::ViewportMetrics;
use serde_json::Value;

const FIXTURE: &str =
    include_str!("../../../tests/fidelity/fixtures/dialog-focus-v1/chromium-linux.json");

/// The capture page's style sheet, as the declarations each element gets.
const BODY: &str = "margin: 0; font-size: 16px; font-family: sans-serif";
const DIALOG: &str = "margin: 4px";
const BUTTON: &str = "display: block; margin: 4px";

fn class_style(class: &str) -> &'static str {
    match class {
        "sc" => {
            "overflow: auto; width: 120px; height: 40px; white-space: nowrap; \
             border: 1px solid #000"
        }
        "wide" => "display: inline-block; width: 600px",
        "none" => "display: none",
        "hidden" => "visibility: hidden",
        other => panic!("the capture page has no class {other}"),
    }
}

struct Page {
    engine: Engine,
    by_id: BTreeMap<String, NodeHandle>,
}

impl Page {
    /// A page at the capture's viewport, 400 by 300 at 1x, with `markup` in
    /// the body.
    fn new(markup: &str) -> Self {
        let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let html = engine.create_native_element(ElementTag::Html).unwrap();
        let body = engine.create_native_element(ElementTag::Body).unwrap();
        let root = engine.root();
        engine.append_child(root, html).unwrap();
        engine.append_child(html, body).unwrap();
        engine.set_attribute(body, "style", BODY).unwrap();
        let mut page = Page {
            engine,
            by_id: BTreeMap::new(),
        };
        page.build(body, markup);
        page.engine.update().unwrap();
        page
    }

    /// The fixture's markup: elements with unquoted attribute values, text,
    /// and `input` as the only void element.
    fn build(&mut self, body: NodeHandle, markup: &str) {
        let mut open = vec![body];
        let mut rest = markup;
        while !rest.is_empty() {
            if let Some(tag) = rest.strip_prefix('<') {
                let end = tag.find('>').expect("an unclosed tag");
                let (inside, after) = (&tag[..end], &tag[end + 1..]);
                rest = after;
                if let Some(name) = inside.strip_prefix('/') {
                    let closed = open.pop().expect("a closing tag without an element");
                    assert_ne!(closed, body, "</{name}> closes the body");
                    continue;
                }
                let mut parts = inside.split_whitespace();
                let name = parts.next().expect("a tag name");
                let node = self.element(name);
                let parent = *open.last().unwrap();
                self.engine.append_child(parent, node).unwrap();
                let mut style = match name {
                    "dialog" => DIALOG.to_owned(),
                    "button" => BUTTON.to_owned(),
                    _ => String::new(),
                };
                for attribute in parts {
                    let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
                    match key {
                        "class" => {
                            if !style.is_empty() {
                                style.push_str("; ");
                            }
                            style.push_str(class_style(value));
                        }
                        "id" => {
                            self.by_id.insert(value.to_owned(), node);
                            self.engine.set_attribute(node, key, value).unwrap();
                        }
                        _ => self.engine.set_attribute(node, key, value).unwrap(),
                    }
                }
                if !style.is_empty() {
                    self.engine.set_attribute(node, "style", &style).unwrap();
                }
                if name != "input" {
                    open.push(node);
                }
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let text = self.engine.create_text(&rest[..end]).unwrap();
                let parent = *open.last().unwrap();
                self.engine.append_child(parent, text).unwrap();
                rest = &rest[end..];
            }
        }
        assert_eq!(open, [body], "unclosed elements in {markup}");
    }

    /// The element `divui` creates for `name`.
    fn element(&mut self, name: &str) -> NodeHandle {
        let tag = match name {
            "button" => ElementTag::Button,
            "input" => ElementTag::Input,
            "div" | "p" | "dialog" => ElementTag::Div,
            "span" | "a" => ElementTag::Span,
            other => panic!("the capture page has no {other}"),
        };
        self.engine.create_native_element_named(tag, name).unwrap()
    }

    fn node(&self, id: &str) -> NodeHandle {
        self.by_id[id]
    }

    /// `#id` of the focused element, or `body` when none is.
    fn focused(&self) -> String {
        let Some(focused) = self.engine.focused() else {
            return "body".to_owned();
        };
        let id = self
            .by_id
            .iter()
            .find(|(_, node)| **node == focused)
            .map(|(id, _)| id.clone());
        format!("#{}", id.expect("the focused element has an id"))
    }

    fn open(&mut self, id: &str, method: &str) {
        let node = self.node(id);
        match method {
            "showModal" => self.engine.show_modal(node).unwrap(),
            "show" => self.engine.show_dialog(node).unwrap(),
            other => panic!("no method {other}"),
        }
    }

    fn is_open(&self, id: &str) -> bool {
        self.engine.is_dialog_open(self.node(id)).unwrap()
    }
}

#[test]
fn every_recorded_focus_matches_chromium() {
    let oracle: Value = serde_json::from_str(FIXTURE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let cases = &oracle["cases"];
    let results = &oracle["results"];
    let mut failures = Vec::new();
    let mut compared = 0;

    for (group, spec) in cases["opened"].as_object().unwrap() {
        let dialog = spec["dialog"].as_str().unwrap().trim_start_matches('#');
        for (case, markup) in spec["markup"].as_object().unwrap() {
            for method in ["showModal", "show"] {
                let key = format!("{method}/{case}");
                let expected = results[group][&key].as_str().unwrap();
                let mut page = Page::new(markup.as_str().unwrap());
                page.open(dialog, method);
                let actual = page.focused();
                compared += 1;
                if actual != expected {
                    failures.push(format!("{group} {key}: div {actual}, chromium {expected}"));
                }
            }
        }
    }

    for (case, markup) in cases["inert"]["markup"].as_object().unwrap() {
        let expected = &results["inert"][case];
        let mut page = Page::new(markup.as_str().unwrap());
        page.open("A", "showModal");
        let after_a = page.focused();
        page.open("B", "show");
        let actual = [
            ("focused_after_A_showModal", Value::from(after_a)),
            ("focused_after_B_show", Value::from(page.focused())),
            ("B_open", Value::from(page.is_open("B"))),
        ];
        for (field, value) in actual {
            compared += 1;
            if value != expected[field] {
                failures.push(format!(
                    "inert {case} {field}: div {value}, chromium {}",
                    expected[field]
                ));
            }
        }
    }

    for (case, spec) in cases["not_rendered"]["cases"].as_object().unwrap() {
        let expected = &results["not_rendered"][case];
        let mut page = Page::new(spec["markup"].as_str().unwrap());
        match spec["first"].as_str().unwrap() {
            "A" => page.open("A", "showModal"),
            "outside" => {
                let outside = page.node("outside");
                page.engine.focus(outside).unwrap();
            }
            other => panic!("no first step {other}"),
        }
        let before = page.focused();
        page.open("B", spec["B"].as_str().unwrap());
        let actual = [
            ("focused_before", Value::from(before)),
            ("focused_after_B", Value::from(page.focused())),
            ("B_open", Value::from(page.is_open("B"))),
        ];
        for (field, value) in actual {
            compared += 1;
            if value != expected[field] {
                failures.push(format!(
                    "not_rendered {case} {field}: div {value}, chromium {}",
                    expected[field]
                ));
            }
        }
    }

    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    // Every recorded value: the opened groups' results, and three fields for
    // each inert and not-rendered case.
    let recorded: usize = results
        .as_object()
        .unwrap()
        .iter()
        .map(|(group, values)| {
            let per_case = if matches!(group.as_str(), "inert" | "not_rendered") {
                3
            } else {
                1
            };
            values.as_object().unwrap().len() * per_case
        })
        .sum();
    assert_eq!(compared, recorded);
}

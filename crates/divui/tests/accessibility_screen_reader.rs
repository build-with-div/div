//! What reaches a screen reader: the tree read through AccessKit's consumer,
//! which the Windows, macOS and Linux adapters are built on.
//!
//! The consumer panics on a tree that breaks its rules, so every page of the
//! `accessibility-tree-v1` captures also goes through it. The announced names
//! and roles are Chromium's for the same pages.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

#[path = "support/accessibility_tree.rs"]
#[allow(dead_code)]
mod accessibility_tree;

use accessibility_tree::build;
use accesskit_consumer::{common_filter, NodeRef, Tree, TreeChangeHandler};
use div::prelude::*;
use div::{AccessibilityLive as Live, AccessibilityRole as Role};
use serde_json::{json, Value};

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-cases.json");

fn page(body: Value) -> Document {
    build(&json!({ "body": body }))
}

/// What is read out, in order: role and name of each node the adapters show.
fn read_out(tree: &Tree) -> Vec<(Role, String)> {
    fn visit(node: NodeRef, found: &mut Vec<(Role, String)>) {
        for child in node.filtered_children(common_filter) {
            let name = if child.label_comes_from_value() {
                child.value()
            } else {
                child.label()
            };
            found.push((child.role(), name.unwrap_or_default()));
            visit(child, found);
        }
    }
    let mut found = Vec::new();
    visit(tree.state().root(), &mut found);
    found
}

fn named(role: Role, name: &str) -> (Role, String) {
    (role, name.to_owned())
}

#[test]
fn every_captured_page_is_a_tree_the_adapters_accept() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    for (name, case) in cases["cases"].as_object().unwrap() {
        let document = build(case);
        let tree = Tree::new(document.accessibility_update().unwrap(), true);
        let mut stack = vec![tree.state().root()];
        let mut count = 0;
        while let Some(node) = stack.pop() {
            count += 1;
            // The adapters follow every relation without a check.
            node.controls().for_each(drop);
            node.labelled_by().for_each(drop);
            let _ = (
                node.label(),
                node.value(),
                node.placeholder(),
                node.active_descendant(),
            );
            if node.supports_text_ranges() {
                let mut text = String::new();
                node.document_range().write_text(&mut text).unwrap();
            }
            stack.extend(node.children());
        }
        assert!(count > 1, "{name} is empty");
    }
}

#[test]
fn a_control_is_read_out_once() {
    let document = page(json!([
        ["h1", {}, "Settings"],
        ["p", {}, "Choose ", ["b", {}, "one"], "."],
        ["div", {"role": "tablist"},
            ["button", {"role": "tab", "aria-selected": "true"}, ["span", {}, "General"]],
            ["button", {"role": "tab", "aria-selected": "false"}, "Privacy"]],
        ["button", {"role": "switch", "aria-checked": "true", "aria-labelledby": "l"}],
        ["span", {"id": "l"}, "Wi-Fi"],
        ["button", {}, ["svg", {"aria-hidden": "true"}], "Save"]
    ]));
    let tree = Tree::new(document.accessibility_update().unwrap(), true);
    assert_eq!(
        read_out(&tree),
        [
            named(Role::Heading, "Settings"),
            named(Role::Paragraph, ""),
            named(Role::Label, "Choose "),
            named(Role::Label, "one"),
            named(Role::Label, "."),
            named(Role::TabList, ""),
            named(Role::Tab, "General"),
            named(Role::Tab, "Privacy"),
            named(Role::Switch, "Wi-Fi"),
            named(Role::Label, "Wi-Fi"),
            named(Role::Button, "Save"),
        ]
    );
}

/// Keeps what an adapter turns into announcements.
#[derive(Default)]
struct Events {
    said: Vec<(Live, String)>,
    focus: Vec<String>,
}

impl TreeChangeHandler for Events {
    fn node_added(&mut self, node: &NodeRef) {
        self.say(node);
    }
    fn node_updated(&mut self, old: &NodeRef, new: &NodeRef) {
        if old.value() != new.value() || old.label() != new.label() {
            self.say(new);
        }
    }
    fn focus_moved(&mut self, _: Option<&NodeRef>, new: Option<&NodeRef>) {
        self.focus
            .push(new.and_then(NodeRef::label).unwrap_or_default());
    }
    fn node_removed(&mut self, _: &NodeRef) {}
}

impl Events {
    fn say(&mut self, node: &NodeRef) {
        if node.live() != Live::Off && node.label_comes_from_value() {
            self.said
                .push((node.live(), node.value().unwrap_or_default()));
        }
    }
}

/// WAI-ARIA 1.2: `status` is polite and `alert` assertive.
#[test]
fn changes_are_announced_and_focus_is_followed() {
    let document = page(json!([
        ["button", {"id": "first"}, "First"],
        ["div", {"role": "listbox", "tabindex": "0", "id": "list", "aria-label": "Fruit"},
            ["div", {"role": "option", "id": "apple"}, "Apple"],
            ["div", {"role": "option", "id": "pear"}, "Pear"]],
        ["div", {"role": "status", "id": "status"}, "Loading"],
        ["div", {"role": "alert", "id": "alert"}],
        ["div", {"id": "plain"}, "Quiet"]
    ]));
    let element = |id: &str| document.element_by_id(id).unwrap().unwrap();
    let mut tree = Tree::new(document.accessibility_update().unwrap(), true);
    let mut follow = || {
        let mut events = Events::default();
        tree.update_and_process_changes(document.accessibility_update().unwrap(), &mut events);
        events
    };

    element("status").set_text("Loaded").unwrap();
    element("plain").set_text("Still quiet").unwrap();
    assert_eq!(follow().said, [(Live::Polite, "Loaded".to_owned())]);

    element("alert").append_text_node("No connection").unwrap();
    assert_eq!(
        follow().said,
        [(Live::Assertive, "No connection".to_owned())]
    );

    element("first").focus().unwrap();
    assert_eq!(follow().focus, ["First"]);

    // A list with an active descendant keeps the focus and names the item.
    element("list").focus().unwrap();
    element("list")
        .set_attribute("aria-activedescendant", "pear")
        .unwrap();
    assert_eq!(follow().focus, ["Pear"]);

    element("first").remove().unwrap();
    element("list")
        .set_attribute("aria-hidden", "true")
        .unwrap();
    element("status").remove().unwrap();
    assert!(follow().said.is_empty());
}

/// A field's text is told by characters and lines.
#[test]
fn the_text_of_a_field_can_be_read_by_word() {
    let document = page(json!([["input", {"id": "field", "value": "Hello big world"}]]));
    let field = document.element_by_id("field").unwrap().unwrap();
    field.set_selection(6, 6).unwrap();
    let tree = Tree::new(document.accessibility_update().unwrap(), true);
    let mut stack = vec![tree.state().root()];
    let node = loop {
        let node = stack.pop().expect("the field");
        if node.role() == Role::TextInput {
            break node;
        }
        stack.extend(node.children());
    };
    assert_eq!(node.value().as_deref(), Some("Hello big world"));
    let mut range = node.text_selection().unwrap();
    range.set_end(range.start().forward_to_word_end());
    let mut word = String::new();
    range.write_text(&mut word).unwrap();
    assert_eq!(word.trim_end(), "big");
}

/// The time to build the tree grows with the page, not with its square. Other
/// work on the machine changes the numbers, so this runs only when asked for.
#[test]
#[ignore = "a measurement"]
fn a_page_four_times_as_long_takes_about_four_times_as_long() {
    let time =
        |rows: usize| {
            let cells = |row: usize| {
                let text = format!("Cell {row}");
                json!([
                    "tr",
                    {},
                    ["td", {}, text],
                    ["td", {}, text],
                    ["td", {}, text]
                ])
            };
            let mut table = vec![
                json!("table"),
                json!({}),
                json!(["tr", {}, ["th", {}, "Name"]]),
            ];
            table.extend((0..rows).map(cells));
            let mut list = vec![json!("ul"), json!({"role": "listbox"})];
            list.extend((0..rows).map(
                |row| json!(["li", {"role": "option"}, ["button", {}, format!("Item {row}")]]),
            ));
            let document = page(json!([table, list]));
            document.update_all().unwrap();
            (0..3)
                .map(|round| {
                    // Any change makes the next update read the page again.
                    document
                        .body()
                        .set_attribute("title", &round.to_string())
                        .unwrap();
                    document.update_all().unwrap();
                    let start = std::time::Instant::now();
                    document.accessibility_update().unwrap();
                    start.elapsed()
                })
                .min()
                .unwrap()
        };
    let (short, long) = (time(100), time(400));
    println!("100 rows: {short:?}, 400 rows: {long:?}");
    assert!(long < short * 8, "100 rows: {short:?}, 400 rows: {long:?}");
}

#[test]
fn authored_ranges_keep_numeric_value_and_optional_spoken_text() {
    // WAI-ARIA 1.2 range properties and Core-AAM 1.2 value mappings.
    // Pinned Chrome 147 exposes the authored numbers even on native range widgets.
    for (tag, extra, role) in [
        ("div", json!({"role":"slider"}), Role::Slider),
        (
            "div",
            json!({"role":"progressbar"}),
            Role::ProgressIndicator,
        ),
        ("div", json!({"role":"spinbutton"}), Role::SpinButton),
        ("div", json!({"role":"meter"}), Role::Meter),
        ("div", json!({"role":"scrollbar"}), Role::ScrollBar),
        ("input", json!({"type":"range"}), Role::Slider),
        ("progress", json!({}), Role::ProgressIndicator),
        ("input", json!({"type":"number"}), Role::SpinButton),
        (
            "input",
            json!({"type":"text", "role":"spinbutton"}),
            Role::SpinButton,
        ),
        ("meter", json!({}), Role::Meter),
    ] {
        for spoken in [None, Some("Level seven")] {
            let mut attrs = json!({
                "min": "1", "max": "6", "value": "4",
                "aria-label": "Level", "aria-valuemin": "2", "aria-valuemax": "9",
                "aria-valuenow": "7"
            });
            attrs
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            if let Some(spoken) = spoken {
                attrs["aria-valuetext"] = json!(spoken);
            }
            let doc = page(json!([[tag, attrs]]));
            let update = doc.accessibility_update().unwrap();
            let (_, node) = update
                .nodes
                .iter()
                .find(|(_, node)| node.role() == role)
                .unwrap();
            assert_eq!(node.numeric_value(), Some(7.0), "{tag} {extra}");
            assert_eq!(node.min_numeric_value(), Some(2.0), "{tag} {extra}");
            assert_eq!(node.max_numeric_value(), Some(9.0), "{tag} {extra}");
            assert_eq!(node.value(), spoken, "{tag} {extra}");
        }
    }
}

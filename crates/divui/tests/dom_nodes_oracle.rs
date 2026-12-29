//! Nodes (`Node`, `Element::insert_node_before`, `replace_child`,
//! `detach_child`, `move_before`) against pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/dom-nodes-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_dom_nodes_oracle.py`, whose documentation
//! describes the steps and records. This test builds the same page in Div,
//! runs every scenario's steps, and after each one compares the exception,
//! the focus and scroll events, every node's links and child list, the
//! focused element, the elements that match `:focus-within`, the scroll
//! offsets, the input's selection, the dialog's state and whether the script
//! animation still runs.
//!
//! Two things in the capture have no counterpart in Div's API. A text node
//! has no method that inserts a child, so those steps cannot be written, and
//! the page's CSS animation (`animation-name`) is not a property Div has. The
//! records Div does not match yet are listed in [`gaps`].

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::typed_style::parse_literal;
use div_engine::EngineError;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/dom-nodes-v1/chromium-linux.json");

/// A frame's length in the replay; the time is not observed.
const FRAME_MS: f64 = 16.0;

div::stylesheet!(marks {
    :modal { opacity: 0.5 }
    :focus-within { z-index: 7 }
});

type Nodes = Rc<Vec<(String, Node)>>;

struct Page {
    document: Document,
    /// The viewport, which stands for `document`.
    viewport: Element,
    nodes: Nodes,
    events: Rc<RefCell<Vec<Value>>>,
    animations: BTreeMap<String, div_engine::AnimationId>,
}

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

fn set(element: &Element, property: StyleProperty, literal: &str) {
    element
        .set_property(property, parse_literal(property, literal).unwrap())
        .unwrap();
}

/// The viewport, as a document listener's current target.
fn viewport(document: &Document) -> Element {
    let seen = Rc::new(RefCell::new(None));
    let slot = seen.clone();
    document
        .on("probe", move |event| {
            *slot.borrow_mut() = event.current_target()
        })
        .unwrap();
    document
        .dispatch_event(&document.body(), &Event::new("probe", true, false))
        .unwrap();
    let viewport = seen.borrow_mut().take();
    viewport.expect("a document listener has a current target")
}

/// The name the capture gives a node.
fn name_of(document: &Document, nodes: &Nodes, node: &Node) -> String {
    if node.is_same_node(&document.body().into()).unwrap() {
        return "body".to_owned();
    }
    nodes
        .iter()
        .find(|(_, candidate)| candidate.is_same_node(node).unwrap())
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| panic!("an unnamed node: {node:?}"))
}

impl Page {
    /// The capture script's `PAGE` with its `STYLE`.
    fn new(oracle: &Value) -> Self {
        let document = Document::new(400, 300).unwrap();
        document.adopt_stylesheet(&marks::SHEET).unwrap();
        let text: BTreeSet<&str> = oracle["text"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();
        let mut nodes: Vec<(String, Node)> = Vec::new();
        for spec in oracle["page"].as_array().unwrap() {
            let (name, value) = (spec[0].as_str().unwrap(), spec[1].as_str().unwrap());
            let node: Node = if text.contains(name) {
                document.create_text_node(value).unwrap().into()
            } else {
                Element::create(&document, value).unwrap().into()
            };
            match spec[2].as_str() {
                None => {}
                Some("body") => document.body().append_node(&node).unwrap(),
                Some(parent) => nodes
                    .iter()
                    .find(|(id, _)| id == parent)
                    .and_then(|(_, node)| node.as_element())
                    .unwrap()
                    .append_node(&node)
                    .unwrap(),
            }
            if value == "input" {
                let input = node.as_element().unwrap();
                input.set_attribute("value", "abcdef").unwrap();
                input.set_selection(6, 6).unwrap();
            }
            nodes.push((name.to_owned(), node));
        }
        let page = Self {
            viewport: viewport(&document),
            document,
            nodes: Rc::new(nodes),
            events: Rc::default(),
            animations: BTreeMap::new(),
        };
        for (name, height) in [("root", "40px"), ("b", "50px")] {
            set(&page.element(name), StyleProperty::Height, height);
            set(&page.element(name), StyleProperty::Overflow, "auto");
        }
        set(&page.element("b1"), StyleProperty::Height, "500px");
        set(&page.element("hidden"), StyleProperty::Display, "none");
        for (name, node) in page.nodes.iter() {
            let Some(element) = node.as_element() else {
                continue;
            };
            for event_type in ["focus", "blur", "focusin", "focusout", "scroll"] {
                let (events, nodes, name) = (page.events.clone(), page.nodes.clone(), name.clone());
                let document = page.document.clone();
                element
                    .on(event_type, move |event| {
                        if event.phase() == Some(EventPhase::Target) {
                            let related = event
                                .related_target()
                                .map(|related| name_of(&document, &nodes, &related.into()));
                            events.borrow_mut().push(json!([event_type, name, related]));
                        }
                    })
                    .unwrap();
            }
        }
        page.frame();
        page
    }

    fn frame(&self) {
        for _ in 0..2 {
            let time = self.document.get_time().unwrap();
            self.document.begin_frame(time + FRAME_MS).unwrap();
        }
    }

    fn node(&self, name: &str) -> Node {
        if name == "document" {
            return (&self.viewport).into();
        }
        self.nodes
            .iter()
            .find(|(id, _)| id == name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .1
            .clone()
    }

    fn element(&self, name: &str) -> Element {
        self.node(name).as_element().unwrap().clone()
    }

    fn name(&self, node: &Node) -> String {
        name_of(&self.document, &self.nodes, node)
    }

    /// Every node's links and children, read through both the node's own
    /// methods and, for an element, the element's.
    fn tree(&self) -> Value {
        let link = |node: Option<Node>| node.map(|node| self.name(&node));
        let tree = self.nodes.iter().map(|(name, node)| {
            let record = json!([
                link(node.parent().unwrap().map(Node::from)),
                link(node.previous_sibling().unwrap()),
                link(node.next_sibling().unwrap()),
                link(node.first_child().unwrap()),
                link(node.last_child().unwrap()),
                names(self, &node.child_nodes().unwrap()),
            ]);
            if let Some(element) = node.as_element() {
                assert_eq!(
                    record,
                    json!([
                        link(element.parent().unwrap().map(Node::from)),
                        link(element.previous_sibling_node().unwrap()),
                        link(element.next_sibling_node().unwrap()),
                        link(element.first_child_node().unwrap()),
                        link(element.last_child_node().unwrap()),
                        names(self, &element.child_nodes().unwrap()),
                    ])
                );
            }
            (name.clone(), record)
        });
        Value::Object(tree.collect())
    }

    /// Run a step; `None` when Div's API cannot express it.
    fn run(&mut self, step: &Value) -> Option<Result<(), Error>> {
        let name = |index: usize| step[index].as_str().unwrap();
        let op = name(0);
        if op != "remove" && op != "frame" && self.node(name(1)).as_text().is_some() {
            return None;
        }
        let child = || step[3].as_str().map(|child| self.node(child));
        Some(match op {
            "insertBefore" => self
                .element(name(1))
                .insert_node_before(self.node(name(2)), child().as_ref()),
            "moveBefore" => self
                .element(name(1))
                .move_before(self.node(name(2)), child().as_ref()),
            "replaceChild" => self
                .element(name(1))
                .replace_child(self.node(name(2)), &child().unwrap()),
            "removeChild" => self.element(name(1)).detach_child(&self.node(name(2))),
            "remove" => self.node(name(1)).detach(),
            "focus" => self.element(name(1)).focus_with(div::FocusOptions {
                prevent_scroll: true,
                ..Default::default()
            }),
            "scroll" => self
                .element(name(1))
                .scroll_to(0.0, step[2].as_f64().unwrap()),
            "select" => self.element(name(1)).set_selection(
                step[2].as_u64().unwrap() as usize,
                step[3].as_u64().unwrap() as usize,
            ),
            "showModal" => self.element(name(1)).show_modal(),
            "animate" => {
                let animation = self.element(name(1)).animate(
                    StyleProperty::Opacity,
                    Keyframes::from_values(0.2_f32, 0.8_f32),
                    AnimationOptions {
                        duration_ms: 1e7,
                        ..Default::default()
                    },
                );
                self.frame();
                animation.map(|id| {
                    self.animations.insert(name(1).to_owned(), id);
                })
            }
            "frame" => {
                self.frame();
                Ok(())
            }
            other => panic!("unknown step {other}"),
        })
    }

    /// Whether the dialog matches `:modal`, which the page's sheet marks.
    fn is_modal(&self) -> bool {
        self.element("m").computed_style().unwrap().opacity == 0.5
    }

    fn record(&self, result: &str, previous: &mut Value) -> Value {
        let tree = self.tree();
        let nodes = if tree == *previous {
            Value::Null
        } else {
            tree.clone()
        };
        *previous = tree;
        let active = self
            .document
            .focused_element()
            .unwrap()
            .map_or_else(|| "body".to_owned(), |element| self.name(&element.into()));
        let offset = |name: &str| self.element(name).scroll_top().unwrap() as i64;
        let selection = self.element("c").selection().unwrap().unwrap();
        let animations = self.animations.iter().map(|(name, id)| {
            let state = self.document.animation_state(*id);
            let runs = state.is_ok_and(|state| state.play_state == PlayState::Running);
            (name.clone(), json!(runs))
        });
        let mut record = json!({
            "result": result,
            "events": self.events.borrow_mut().drain(..).collect::<Vec<_>>(),
            "nodes": nodes,
            "active": active,
            "scroll": {"root": offset("root"), "b": offset("b")},
            "selection": [selection.0, selection.1],
            "modal": [self.element("m").get_attribute("open").unwrap().is_some(), self.is_modal()],
            "animations": Value::Object(animations.collect()),
        });
        record["focusWithin"] = self.focus_within();
        record
    }

    /// The elements that match `:focus-within`, which the page's sheet marks.
    /// A computed style is a snapshot of the last update, where Chromium's
    /// `matches` is always current, so this updates the document first.
    fn focus_within(&self) -> Value {
        self.document.update_all().unwrap();
        let matching = self.nodes.iter().filter_map(|(name, node)| {
            let style = node.as_element()?.computed_style().unwrap();
            (style.z_index == Some(7)).then_some(name)
        });
        json!(matching.collect::<Vec<_>>())
    }
}

fn names(page: &Page, nodes: &[Node]) -> Vec<String> {
    nodes.iter().map(|node| page.name(node)).collect()
}

/// The DOM's name for an edit's error, as `div::node` documents it.
fn exception(result: Result<(), Error>) -> &'static str {
    match result {
        Ok(()) => "ok",
        Err(Error::Engine(EngineError::Cycle | EngineError::Hierarchy(_))) => {
            "HierarchyRequestError"
        }
        Err(Error::Engine(EngineError::InvalidSibling)) => "NotFoundError",
        Err(error) => panic!("unexpected error: {error}"),
    }
}

/// Where Div does not match the capture yet: each `(field, Div's value)` of
/// a step's record. The rest of the record must still match, and a gap that
/// closes fails the test.
///
/// - Chromium scrolls a focused element into view at the first layout after
///   `moveBefore` moved it, even with preventScroll on the initial focus.
///   Div does not reveal it on that move.
/// - Chromium's script animation runs again once its removed target is
///   inserted. Div's detach cancels it.
/// - Until the next frame blurs it, a focused element moved into a
///   `display: none` parent does not match `:focus-within` in Chromium, and
///   its new parent does. In Div both match.
fn gaps(scenario: &str, step: usize) -> Vec<(&'static str, Value)> {
    let unscrolled = ("scroll", json!({"root": 0, "b": 0}));
    match (scenario, step) {
        ("focus_move_self", 5 | 6) | ("focus_move_ancestor", 1 | 2) => vec![unscrolled],
        ("focus_move_self", 7) | ("focus_move_ancestor", 3) => {
            vec![unscrolled, ("events", json!([]))]
        }
        ("focus_move_into_hidden", 1) => vec![("focusWithin", json!(["a1", "hidden"]))],
        ("animation_removed_and_inserted", 3 | 4) => {
            vec![("animations", json!({"a": false}))]
        }
        _ => Vec::new(),
    }
}

#[test]
fn every_mutation_leaves_chromiums_tree_and_state() {
    let oracle = oracle();
    let mut failures = Vec::new();
    let (mut compared, mut without_api) = (0, 0);
    for (scenario, steps) in oracle["scenarios"].as_object().unwrap() {
        let mut page = Page::new(&oracle);
        let mut previous = page.tree();
        assert_eq!(previous, oracle["initial"], "{scenario}: the page");
        page.events.borrow_mut().clear();
        for (index, step) in steps.as_array().unwrap().iter().enumerate() {
            let (step, expected) = (&step[0], &step[1]);
            let Some(result) = page.run(step) else {
                assert_ne!(expected["result"], "ok", "{scenario}: {step}");
                without_api += 1;
                continue;
            };
            let actual = page.record(exception(result), &mut previous);
            let mut expected = expected.clone();
            // Div has no CSS animation, so only the script animation counts.
            for state in expected["animations"].as_object_mut().unwrap().values_mut() {
                *state = state["script"].clone();
            }
            for (field, value) in gaps(scenario, index) {
                assert_ne!(
                    actual[field], expected[field],
                    "{scenario} {index}: the gap in `{field}` is closed; remove it"
                );
                expected[field] = value;
            }
            for (field, expected) in expected.as_object().unwrap() {
                if actual[field] != *expected {
                    failures.push(format!(
                        "{scenario} {index} {step} {field}: Chromium {expected}, Div {}",
                        actual[field]
                    ));
                }
            }
            compared += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((compared, without_api), (221, 4));
}

#[test]
fn node_types_and_names_match_chromium() {
    let document = Document::new(200, 100).unwrap();
    for record in oracle()["names"].as_array().unwrap() {
        let made = record[0].as_str().unwrap();
        let node: Node = if made == "#text" {
            document.create_text_node("text").unwrap().into()
        } else {
            Element::create(&document, made).unwrap().into()
        };
        assert_eq!(json!(node.node_type() as u16), record[1], "{made}");
        assert_eq!(json!(node.node_name().unwrap()), record[2], "{made}");
    }
    assert_eq!(
        Node::from(viewport(&document)).node_name().unwrap(),
        "#document"
    );
}

#[test]
fn contains_matches_chromium() {
    let oracle = oracle();
    let page = Page::new(&oracle);
    for (outer, node) in page.nodes.iter() {
        let contained: Vec<&str> = page
            .nodes
            .iter()
            .filter(|(_, inner)| node.contains(inner).unwrap())
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(json!(contained), oracle["contains"][outer], "{outer}");
    }
}

/// Div's own rules, which the capture has no counterpart for: `html` and
/// `body` stay in place, and a node of another document is refused rather
/// than adopted.
#[test]
fn document_roots_and_other_documents_are_refused() {
    let document = Document::new(200, 100).unwrap();
    let body = document.body();
    let html = document.document_element();
    let line = Element::create(&document, "p").unwrap();
    body.append_node(&line).unwrap();
    let body_node = Node::from(&body);
    let refused =
        |result: Result<(), Error>| matches!(result, Err(Error::Engine(EngineError::RootRemoval)));
    assert!(refused(line.append_node(&body)));
    assert!(refused(line.move_before(&body, None)));
    assert!(refused(html.replace_child(&line, &body_node)));
    assert!(refused(html.detach_child(&body_node)));
    assert!(refused(body_node.detach()));
    assert!(refused(body_node.remove()));

    let other = Document::new(200, 100).unwrap();
    let foreign = Node::from(other.create_text_node("other").unwrap());
    let line_node = Node::from(&line);
    let wrong = |result: Result<(), Error>| {
        matches!(result, Err(Error::Engine(EngineError::WrongDocument)))
    };
    assert!(wrong(line.append_node(&foreign)));
    assert!(wrong(body.insert_node_before(&line, Some(&foreign))));
    assert!(wrong(body.replace_child(&foreign, &line_node)));
    assert!(wrong(body.detach_child(&foreign)));
    assert!(wrong(body.move_before(&foreign, None)));
    assert!(!foreign.contains(&line_node).unwrap());
    assert!(!foreign.is_same_node(&line_node).unwrap());
    assert_eq!(body.child_nodes().unwrap().len(), 1);
}

/// A focus callback runs between the checks and the edit, and can undo what
/// they saw. The edit is then refused, not applied to the wrong place.
#[test]
fn a_blur_callback_that_moves_the_reference_node_refuses_the_edit() {
    let document = Document::new(200, 100).unwrap();
    let body = document.body();
    let button = Element::create(&document, "button").unwrap();
    let reference = Element::create(&document, "p").unwrap();
    let elsewhere = Element::create(&document, "div").unwrap();
    for child in [&button, &reference, &elsewhere] {
        body.append_node(child).unwrap();
    }
    for edit in ["insert", "replace"] {
        body.move_before(&reference, Some(&(&elsewhere).into()))
            .unwrap();
        button.focus().unwrap();
        let (moved, target) = (reference.clone(), elsewhere.clone());
        let listener = button
            .on("blur", move |_| target.append_node(&moved).unwrap())
            .unwrap();
        let node = Node::from(&reference);
        let result = match edit {
            "insert" => body.insert_node_before(&button, Some(&node)),
            _ => body.replace_child(&button, &node),
        };
        assert_eq!(exception(result), "NotFoundError", "{edit}");
        assert!(reference
            .parent()
            .unwrap()
            .unwrap()
            .is_same_node(&elsewhere)
            .unwrap());
        assert!(body
            .first_child()
            .unwrap()
            .unwrap()
            .is_same_node(&button)
            .unwrap());
        listener.remove().unwrap();
    }
}

/// `For` moves the rows it keeps, so a reorder keeps the focus and the
/// scroll offset inside a row.
#[test]
fn reordering_for_rows_keeps_focus_and_scroll() {
    let document = Document::new(200, 200).unwrap();
    with_document(&document, || {
        let items = create_signal(vec!["a", "b", "c"]);
        let list = For(
            move || items.get(),
            |item| *item,
            |item| {
                view! {
                    <div id={item} style:height="20px" style:overflow="auto">
                        <button style:height="80px">{item}</button>
                    </div>
                }
            },
        );
        mount_view(&document.body(), list);
        document.update_all().unwrap();
        let row = document.element_by_id("b").unwrap().unwrap();
        let button = row.first_child().unwrap().unwrap();
        row.scroll_to(0.0, 30.0).unwrap();
        button.focus().unwrap();
        items.set(vec!["c", "b", "a"]);
        let focused = document.focused_element().unwrap().unwrap();
        assert!(focused.is_same_node(&button).unwrap());
        assert_eq!(row.scroll_top().unwrap(), 30.0);
    });
}

/// An app can take a row out of the list with the node methods. A later
/// update puts a row it keeps back in its place.
#[test]
fn for_puts_back_a_kept_row_that_the_app_took_out() {
    let document = Document::new(200, 200).unwrap();
    with_document(&document, || {
        let items = create_signal(vec!["a", "b", "c"]);
        let list = For(
            move || items.get(),
            |item| *item,
            |item| view! { <p id={item}>{item}</p> },
        );
        mount_view(&document.body(), list);
        document.update_all().unwrap();
        let row = |id: &str| document.element_by_id(id).unwrap().unwrap();
        let rows = ["a", "b", "c"].map(row);
        let container = rows[0].parent().unwrap().unwrap();
        let elsewhere = Element::create(&document, "div").unwrap();
        for order in [["c", "b", "a"], ["b", "a", "c"]] {
            // Out of the document, first alone and then inside another tree.
            Node::from(&rows[1]).detach().unwrap();
            if order[0] == "b" {
                elsewhere.append_node(&rows[1]).unwrap();
            }
            items.set(order.to_vec());
            let mut now = container.child_nodes().unwrap();
            // The empty text node that keeps the list's place.
            let end = now.pop().unwrap();
            assert_eq!(end.as_text().unwrap().data().unwrap(), "");
            assert_eq!(now.len(), 3);
            for (node, id) in now.iter().zip(order) {
                assert!(
                    node.is_same_node(&row(id).into()).unwrap(),
                    "{order:?}: {id}"
                );
            }
        }
    });
}

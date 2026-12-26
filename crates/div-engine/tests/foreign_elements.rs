//! SVG and MathML elements in the engine: what follows the namespace rather
//! than the kind or the name. The names, attributes and selectors themselves
//! are compared with Chromium in `crates/divui/tests/element_names_oracle.rs`.

use div_dom::{AttributeNamespace, ElementTag, Namespace};
use div_engine::{AccessibilityRole, Engine, EngineError, NodeHandle, ViewportMetrics};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::Style;

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(200.0, 200.0, 1.0).unwrap()).unwrap()
}

fn svg(engine: &mut Engine, name: &str) -> NodeHandle {
    let element = engine
        .create_foreign_element(Namespace::Svg, None, name)
        .unwrap();
    engine.append_child(engine.root(), element).unwrap();
    element
}

fn matches(engine: &Engine, element: NodeHandle, selector: &str) -> bool {
    let list = parse_selector_list(selector, None).unwrap();
    engine.matches_selector_list(element, &list).unwrap()
}

fn sheet(origin: CascadeOrigin, selector: &str) -> StyleSheet {
    StyleSheet::new(origin).with_rule(StyleRule::new(
        parse_selector_list(selector, None).unwrap(),
        Style::default().opacity(0.5),
    ))
}

fn opacity(engine: &Engine, element: NodeHandle) -> f32 {
    engine.computed_style(element).unwrap().opacity
}

#[test]
fn html_elements_need_a_native_kind() {
    assert!(matches!(
        engine().create_foreign_element(Namespace::Html, None, "div"),
        Err(EngineError::InvalidInput(_))
    ));
}

#[test]
fn only_elements_have_a_namespace() {
    let mut engine = engine();
    let shape = svg(&mut engine, "clipPath");
    assert_eq!(engine.element_tag(shape).unwrap(), ElementTag::Svg);
    assert_eq!(engine.namespace(shape).unwrap(), Some(Namespace::Svg));
    let html = engine.create_native_element(ElementTag::Svg).unwrap();
    assert_eq!(engine.namespace(html).unwrap(), Some(Namespace::Html));
    let text = engine.create_text("x").unwrap();
    assert_eq!(engine.namespace(text).unwrap(), None);
    assert_eq!(engine.namespace(engine.root()).unwrap(), None);
}

/// An attribute change restyles by the attribute's own case.
#[test]
fn attribute_changes_restyle_svg_elements() {
    let mut engine = engine();
    let element = svg(&mut engine, "svg");
    engine
        .adopt_style_sheet(&sheet(CascadeOrigin::Author, "[viewBox], .on, #here"))
        .unwrap();
    for (name, value) in [
        ("viewBox", "0 0 1 1"),
        ("viewbox", ""),
        ("class", "on"),
        ("id", "here"),
    ] {
        assert_eq!(opacity(&engine, element), 1.0, "{name}");
        engine.set_attribute(element, name, value).unwrap();
        assert_eq!(opacity(&engine, element), 0.5, "{name}");
        assert!(engine.remove_attribute(element, name).unwrap());
        assert_eq!(opacity(&engine, element), 1.0, "{name}");
    }
    for (name, value) in [("CLASS", "on"), ("ID", "here")] {
        engine.set_attribute(element, name, value).unwrap();
        assert_eq!(opacity(&engine, element), 1.0, "{name}");
    }
    assert_eq!(engine.element_by_id("here"), None);
    engine
        .set_attribute_ns(element, AttributeNamespace::XLink, "id", "here")
        .unwrap();
    assert_eq!(engine.element_by_id("here"), None);
    engine.set_attribute(element, "xml:id", "here").unwrap();
    assert_eq!(engine.element_by_id("here"), None);
}

#[test]
fn user_agent_rules_are_for_html_elements() {
    let mut engine = engine();
    let foreign = svg(&mut engine, "p");
    let html = engine
        .create_native_element_named(ElementTag::Div, "p")
        .unwrap();
    engine.append_child(engine.root(), html).unwrap();
    let id = engine
        .adopt_style_sheet(&sheet(CascadeOrigin::UserAgent, "p"))
        .unwrap();
    assert_eq!(opacity(&engine, html), 0.5);
    assert_eq!(opacity(&engine, foreign), 1.0);
    engine.remove_style_sheet(id).unwrap();
    engine
        .adopt_style_sheet(&sheet(CascadeOrigin::Author, "p"))
        .unwrap();
    assert_eq!(opacity(&engine, foreign), 0.5);
}

/// An SVG element named after an HTML element has none of its behavior.
#[test]
fn html_names_mean_nothing_outside_the_html_namespace() {
    let mut engine = engine();
    for namespace in [Namespace::Svg, Namespace::MathMl] {
        for name in ["dialog", "details", "button", "input"] {
            let element = engine
                .create_foreign_element(namespace, None, name)
                .unwrap();
            engine.append_child(engine.root(), element).unwrap();
            for (attribute, value) in [("open", ""), ("disabled", ""), ("type", "checkbox")] {
                engine.set_attribute(element, attribute, value).unwrap();
            }
            for selector in [":open", ":modal", ":disabled", ":enabled", ":read-only"] {
                assert!(!matches(&engine, element, selector), "{name}{selector}");
            }
            assert!(matches(&engine, element, name));
        }
    }
}

#[test]
fn accessibility_roles_follow_the_namespace() {
    let mut engine = engine();
    let root = svg(&mut engine, "svg");
    let shape = svg(&mut engine, "path");
    let dialog = svg(&mut engine, "dialog");
    engine.update().unwrap();
    let nodes = engine.accessibility_snapshot().unwrap();
    let role = |element: NodeHandle| {
        let id = engine.accessibility_node_id(element).unwrap();
        let node = nodes.iter().find(|(node, _)| *node == id);
        node.map(|(_, node)| node.role())
    };
    assert_eq!(role(root), Some(AccessibilityRole::Image));
    assert_eq!(role(shape), Some(AccessibilityRole::GenericContainer));
    assert_eq!(role(dialog), Some(AccessibilityRole::GenericContainer));
}

/// HTML content of an SVG element has no box (oracle layouts `html_in_svg`),
/// so nobody can focus it or reach it with assistive technology. In a
/// `foreignObject` it has one, whatever the size of that (`html-buttons` in
/// `svg-embedded-v1`).
#[test]
fn html_content_of_an_svg_takes_no_focus_and_is_not_accessible() {
    let mut engine = engine();
    let root = svg(&mut engine, "svg");
    let object = engine
        .create_foreign_element(Namespace::Svg, None, "foreignObject")
        .unwrap();
    engine.append_child(root, object).unwrap();
    let block = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(object, block).unwrap();
    let button = engine.create_native_element(ElementTag::Button).unwrap();
    let exposed = |engine: &mut Engine, element: NodeHandle| {
        let id = engine.accessibility_node_id(element).unwrap();
        let nodes = engine.accessibility_snapshot().unwrap();
        nodes.iter().any(|(node, _)| *node == id)
    };
    let shape = svg(&mut engine, "g");
    engine.detach(shape).unwrap();
    engine.append_child(root, shape).unwrap();
    for (parent, has_a_box) in [(root, false), (shape, false), (object, true), (block, true)] {
        engine.append_child(parent, button).unwrap();
        engine.update().unwrap();
        assert_eq!(engine.can_focus(button).unwrap(), has_a_box);
        assert_eq!(exposed(&mut engine, button), has_a_box);
        let next = has_a_box.then_some(button);
        assert_eq!(engine.next_focus_target(1).unwrap(), next);
        engine.detach(button).unwrap();
    }
    // SVG's own elements stay in the tree.
    assert!(exposed(&mut engine, root));
    assert!(exposed(&mut engine, object));
    engine.append_child(engine.root(), button).unwrap();
    engine.update().unwrap();
    assert!(engine.can_focus(button).unwrap());
    assert!(exposed(&mut engine, button));
    assert_eq!(engine.next_focus_target(1).unwrap(), Some(button));
}

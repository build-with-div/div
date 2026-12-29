//! `outer_html` writes the attributes an author gave a control. The live
//! value and an option's live selectedness are no attributes (HTML, "The
//! input element", value mode; "The option element", selectedness), and an
//! attribute has the place in which it was first set (DOM, "append an
//! attribute").

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(96.0, 64.0, 1.0).unwrap()).unwrap()
}

fn append(
    engine: &mut Engine,
    parent: NodeHandle,
    tag: ElementTag,
    name: &str,
    attributes: &[(&str, &str)],
) -> NodeHandle {
    let element = engine.create_native_element_named(tag, name).unwrap();
    for (name, value) in attributes {
        engine.set_attribute(element, *name, *value).unwrap();
    }
    engine.append_child(parent, element).unwrap();
    element
}

fn input(engine: &mut Engine, attributes: &[(&str, &str)]) -> NodeHandle {
    append(
        engine,
        engine.root(),
        ElementTag::Input,
        "input",
        attributes,
    )
}

#[test]
fn a_value_that_was_set_or_typed_is_not_in_the_markup() {
    let mut engine = engine();
    let password = input(&mut engine, &[("type", "password")]);
    engine.set_control_value(password, "secret").unwrap();
    assert_eq!(
        engine.outer_html(password).unwrap(),
        "<input type=\"password\">"
    );
    let name = input(&mut engine, &[("value", "first"), ("id", "a")]);
    engine.set_control_value(name, "second").unwrap();
    assert_eq!(
        engine.outer_html(name).unwrap(),
        "<input value=\"first\" id=\"a\">"
    );
    engine.set_attribute(name, "value", "third").unwrap();
    assert_eq!(engine.control_state(name).unwrap().unwrap().value, "second");
    assert_eq!(
        engine.outer_html(name).unwrap(),
        "<input value=\"third\" id=\"a\">"
    );
}

/// HTML's value modes "default" and "default/on", and the `value` of a button,
/// a progress bar and a meter, which reflects: there is no other value.
#[test]
fn a_value_that_is_the_attribute_is_in_the_markup() {
    let mut engine = engine();
    for kind in [
        "hidden", "submit", "reset", "button", "image", "checkbox", "radio",
    ] {
        let control = input(&mut engine, &[("type", kind)]);
        engine.set_control_value(control, "2").unwrap();
        engine.set_attribute(control, "id", "a").unwrap();
        let html = |value| format!("<input type=\"{kind}\" value=\"{value}\" id=\"a\">");
        assert_eq!(engine.outer_html(control).unwrap(), html(2));
        engine.set_attribute(control, "value", "3").unwrap();
        assert_eq!(engine.outer_html(control).unwrap(), html(3));
    }
    for (tag, name) in [
        (ElementTag::Button, "button"),
        (ElementTag::Progress, "progress"),
        (ElementTag::Meter, "meter"),
    ] {
        let root = engine.root();
        let control = append(&mut engine, root, tag, name, &[("value", "0")]);
        engine.set_control_value(control, "1").unwrap();
        let html = format!("<{name} value=\"1\"></{name}>");
        assert_eq!(engine.outer_html(control).unwrap(), html);
    }
}

#[test]
fn a_value_attribute_set_after_an_empty_value_is_in_the_markup() {
    let mut engine = engine();
    let field = input(&mut engine, &[]);
    engine.set_control_value(field, "").unwrap();
    engine.set_attribute(field, "value", "first").unwrap();
    assert_eq!(engine.control_state(field).unwrap().unwrap().value, "");
    assert_eq!(engine.outer_html(field).unwrap(), "<input value=\"first\">");
}

#[test]
fn the_value_a_range_takes_is_not_in_the_markup() {
    let mut engine = engine();
    let range = input(&mut engine, &[("type", "range"), ("max", "9")]);
    assert_eq!(
        engine.outer_html(range).unwrap(),
        "<input type=\"range\" max=\"9\">"
    );
    for (name, value) in [("step", "0.5"), ("value", "70")] {
        engine.set_attribute(range, name, value).unwrap();
    }
    let html = "<input type=\"range\" max=\"9\" step=\"0.5\" value=\"70\">";
    assert_eq!(engine.outer_html(range).unwrap(), html);
    assert_eq!(engine.control_state(range).unwrap().unwrap().value, "9");
}

#[test]
fn an_option_keeps_the_selected_it_was_written_with() {
    let mut engine = engine();
    let root = engine.root();
    let select = append(&mut engine, root, ElementTag::Select, "select", &[]);
    for attributes in [&[("value", "a")][..], &[("value", "b"), ("selected", "")]] {
        append(
            &mut engine,
            select,
            ElementTag::Option,
            "option",
            attributes,
        );
    }
    let html = engine.outer_html(select).unwrap();
    engine.set_control_value(select, "a").unwrap();
    assert_eq!(engine.outer_html(select).unwrap(), html);
    assert_eq!(
        html,
        "<select><option value=\"a\"></option><option value=\"b\" selected=\"\"></option></select>"
    );
}

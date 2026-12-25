//! Element and attribute names, namespaces, selectors and clones against
//! pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/element-names-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_element_names_oracle.py`, which describes each
//! section. These tests make the same calls in Div and compare every record.
//! What still differs is listed by name, and a listed difference that goes
//! away fails too.
use div::prelude::*;
use div::{AttributeNamespace, Namespace, StylePreset};
use div_dom::{attribute_name_parts, element_name_parts, NameError};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{ListStyleType, Position, Style, TextAlign, WhiteSpace};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/element-names-v1/chromium-linux.json");

fn oracle() -> Value {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap())
        .unwrap()
}

fn list(value: &Value) -> &Vec<Value> {
    let list = value.as_array().expect("a list");
    assert!(!list.is_empty());
    list
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a string")
}

fn namespace(value: &Value) -> Namespace {
    match text(value) {
        "html" => Namespace::Html,
        "svg" => Namespace::Svg,
        "mathml" => Namespace::MathMl,
        other => panic!("namespace {other}"),
    }
}

fn namespace_name(namespace: Namespace) -> &'static str {
    match namespace {
        Namespace::Html => "html",
        Namespace::Svg => "svg",
        Namespace::MathMl => "mathml",
    }
}

fn attribute_namespace(value: &Value) -> AttributeNamespace {
    match value.as_str() {
        None => AttributeNamespace::None,
        Some("xlink") => AttributeNamespace::XLink,
        Some("xml") => AttributeNamespace::Xml,
        Some(other) => panic!("namespace {other}"),
    }
}

fn exception(error: NameError) -> &'static str {
    match error {
        NameError::InvalidCharacter => "InvalidCharacterError",
        NameError::Namespace => "NamespaceError",
    }
}

/// `[namespace, prefix, localName, tagName, nodeName]`.
fn identity(element: &Element) -> Value {
    let namespace = element.namespace().unwrap().unwrap();
    assert_eq!(element.namespace_uri().unwrap(), Some(namespace.uri()));
    json!([
        namespace_name(namespace),
        element.prefix().unwrap(),
        element.local_name().unwrap(),
        element.tag_name().unwrap(),
        element.node_name().unwrap(),
    ])
}

/// Whether the element's attributes are the captured `[namespace, prefix,
/// localName, name, value]` rows, in order.
fn has_attributes(element: &Element, expected: &Value) -> bool {
    let rows = expected.as_array().unwrap();
    let pairs: Vec<_> = rows
        .iter()
        .map(|row| (text(&row[3]).to_owned(), text(&row[4]).to_owned()))
        .collect();
    element.attributes().unwrap() == pairs
        && rows.iter().all(|row| {
            element
                .get_attribute_ns(attribute_namespace(&row[0]), text(&row[2]))
                .unwrap()
                .as_deref()
                == row[4].as_str()
        })
}

/// Run one attribute step and return the exception Chromium would throw.
fn step(element: &Element, step: &Value) -> Option<&'static str> {
    match text(&step[0]) {
        "set" => element
            .set_attribute(text(&step[1]), text(&step[2]))
            .unwrap(),
        "remove" => {
            element.remove_attribute(text(&step[1])).unwrap();
        }
        "set_ns" => {
            let (namespace, name) = (attribute_namespace(&step[1]), text(&step[2]));
            let result = element.set_attribute_ns(namespace, name, text(&step[3]));
            let rejected = attribute_name_parts(namespace, name).err();
            assert_eq!(result.is_err(), rejected.is_some(), "{name:?}");
            return rejected.map(exception);
        }
        "remove_ns" => {
            element
                .remove_attribute_ns(attribute_namespace(&step[1]), text(&step[2]))
                .unwrap();
        }
        other => panic!("step {other}"),
    }
    None
}

/// An element with its steps applied. A null namespace is `createElement`.
fn element(document: &Document, spec: &Value, name: &Value, steps: &Value) -> Element {
    let element = match spec {
        Value::Null => Element::create(document, text(name)),
        spec => Element::create_ns(document, namespace(spec), text(name)),
    }
    .unwrap();
    for each in steps.as_array().unwrap() {
        assert_eq!(step(&element, each), None);
    }
    element
}

/// The oracle's `[namespace, name, steps, children]` tree, in tree order.
fn build(document: &Document, spec: &Value, parent: &Element, elements: &mut Vec<Element>) {
    let element = element(document, &spec[0], &spec[1], &spec[2]);
    parent.append_child(&element).unwrap();
    elements.push(element.clone());
    for child in spec[3].as_array().unwrap() {
        build(document, child, &element, elements);
    }
}

#[test]
fn create_names_match_chromium() {
    let (oracle, document) = (oracle(), document());
    for row in list(&oracle["create"]) {
        let name = text(&row["name"]);
        let created = Element::create(&document, name);
        if name == "foreignObject" {
            // Chromium makes an unknown HTML element `foreignobject`; Div
            // keeps its shorthand for a native viewport.
            assert_eq!(
                created.unwrap().local_name().unwrap().as_deref(),
                Some("div")
            );
            continue;
        }
        match created {
            Ok(element) => assert_eq!(identity(&element), row["result"], "{name:?}"),
            Err(error) => {
                assert!(matches!(error, Error::UnknownTag(_)), "{name:?}: {error}");
                assert_eq!(row["result"], "InvalidCharacterError", "{name:?}");
            }
        }
    }
}

#[test]
fn create_ns_names_match_chromium() {
    let (oracle, document) = (oracle(), document());
    for row in list(&oracle["create_ns"]) {
        let name = text(&row["name"]);
        match Element::create_ns(&document, namespace(&row["namespace"]), name) {
            Ok(element) => {
                assert_eq!(identity(&element), row["result"], "{row}");
                let kind = element.kind().unwrap();
                match element.namespace().unwrap().unwrap() {
                    Namespace::Svg => assert_eq!(kind, ElementTag::Svg, "{row}"),
                    Namespace::MathMl => assert_eq!(kind, ElementTag::Span, "{row}"),
                    Namespace::Html => {}
                }
            }
            Err(error) => {
                assert!(matches!(error, Error::UnknownTag(_)), "{name:?}: {error}");
                let rejected = element_name_parts(name).unwrap_err();
                assert_eq!(row["result"], exception(rejected), "{row}");
            }
        }
    }
}

#[test]
fn attributes_match_chromium() {
    let (oracle, document) = (oracle(), document());
    let mut accepted = Vec::new();
    for (scenario, data) in oracle["attributes"].as_object().unwrap() {
        let element = element(
            &document,
            &data["element"][0],
            &data["element"][1],
            &json!([]),
        );
        for (each, record) in list(&data["steps"]).iter().zip(list(&data["records"])) {
            let thrown = step(&element, each);
            if each[0] == "set" && record[0] == "InvalidCharacterError" {
                // `set_attribute` does not check names.
                accepted.push(text(&each[1]).to_owned());
                continue;
            }
            assert_eq!(json!(thrown), record[0], "{scenario} {each}");
            assert!(
                has_attributes(&element, &record[1]),
                "{scenario} {each}: {:?}, not {}",
                element.attributes().unwrap(),
                record[1]
            );
        }
    }
    assert_eq!(
        accepted,
        ["", "a b", "a\tb", "a\0", "a/b", "a>", "a=", "=", "=a", "a:=", "/:a", "a/:b"]
    );
}

#[test]
fn attribute_reads_match_chromium() {
    let (oracle, document) = (oracle(), document());
    for (scenario, data) in oracle["reads"].as_object().unwrap() {
        let element = element(
            &document,
            &data["element"][0],
            &data["element"][1],
            &data["steps"],
        );
        for read in list(&data["plain"]) {
            let value = element.get_attribute(text(&read[0])).unwrap();
            assert_eq!(json!(value), read[1], "{scenario} {read}");
            assert_eq!(json!(value.is_some()), read[2], "{scenario} {read}");
        }
        for read in list(&data["ns"]) {
            let value = element
                .get_attribute_ns(attribute_namespace(&read[0]), text(&read[1]))
                .unwrap();
            assert_eq!(json!(value), read[2], "{scenario} {read}");
        }
    }
}

/// The elements a style rule with each selector applies to. The capture
/// checked that Chromium's style rules and `querySelectorAll` agree.
#[test]
fn selectors_match_chromium() {
    let (oracle, document) = (oracle(), document());
    let mut elements = Vec::new();
    build(&document, &oracle["tree"], &document.body(), &mut elements);
    let id = |element: &Element| {
        element
            .get_attribute_ns(AttributeNamespace::None, "id")
            .unwrap()
            .unwrap_or_else(|| format!("({})", element.get_attribute("id").unwrap().unwrap()))
    };
    for row in list(&oracle["selectors"]) {
        let selector = text(&row["selector"]);
        let Some(expected) = row["ids"].as_array() else {
            // `[type=text s]`: Chromium has no `s` flag.
            assert!(parse_selector_list(selector, None).is_err(), "{selector}");
            continue;
        };
        let rule = StyleRule::new(
            parse_selector_list(selector, None).unwrap(),
            Style::default().z_index(7),
        );
        let sheet = document
            .adopt_stylesheet(&StyleSheet::new(CascadeOrigin::Author).with_rule(rule))
            .unwrap();
        let styled: Vec<_> = elements
            .iter()
            .filter(|element| element.computed_style().unwrap().z_index == Some(7))
            .map(id)
            .collect();
        assert_eq!(json!(styled), json!(expected), "{selector}");
        document.remove_stylesheet(sheet).unwrap();
    }
}

#[test]
fn clones_match_chromium() {
    let (oracle, document) = (oracle(), document());
    let mut elements = Vec::new();
    build(&document, &oracle["tree"], &document.body(), &mut elements);
    let mut pending = vec![elements[0].clone_subtree().unwrap()];
    for (index, row) in list(&oracle["clone"]).iter().enumerate() {
        let element = pending.pop().expect("as many elements as Chromium");
        let mut children = Vec::new();
        let mut child = element.first_child().unwrap();
        while let Some(next) = child {
            child = next.next_sibling().unwrap();
            children.push(next);
        }
        pending.extend(children.into_iter().rev());
        assert_eq!(
            identity(&element).as_array().unwrap()[..4],
            row.as_array().unwrap()[..4]
        );
        assert!(has_attributes(&element, &row[4]), "{row}");
        assert_eq!(element.kind().unwrap(), elements[index].kind().unwrap());
    }
    assert!(pending.is_empty());
}

#[test]
fn languages_match_chromium() {
    let (oracle, document) = (oracle(), document());
    for row in list(&oracle["locales"]) {
        let name = if row["namespace"] == "html" {
            "div"
        } else {
            "g"
        };
        let element = element(&document, &row["namespace"], &json!(name), &row["steps"]);
        document.body().append_child(&element).unwrap();
        let locale = match element.computed_style().unwrap().locale.as_deref() {
            // Chromium computes an empty language to `auto`.
            None | Some("") => "auto".to_owned(),
            Some(language) => format!("\"{language}\""),
        };
        assert_eq!(json!(locale), row["locale"], "{row}");
        element.remove().unwrap();
    }
}

/// Computed values with the browser style preset: HTML's default style and
/// its `hidden` attribute do not reach SVG or MathML elements.
#[test]
fn default_styles_match_chromium() {
    let (oracle, document) = (oracle(), document());
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let mut differences = Vec::new();
    for row in list(&oracle["styles"]) {
        let (namespace, name) = (&row["element"][0], &row["element"][1]);
        let element = element(&document, namespace, name, &row["steps"]);
        document.body().append_child(&element).unwrap();
        let style = element.computed_style().unwrap();
        let display = match style.display {
            Display::Inline => "inline",
            Display::Block => "block",
            Display::InlineBlock => "inline-block",
            Display::None => "none",
            ref other => panic!("{row}: {other:?}"),
        };
        let computed = &row["computed"];
        if computed["display"] != display {
            differences.push(format!(
                "{} {}: {} {display}",
                text(namespace),
                text(name),
                text(&computed["display"])
            ));
        }
        assert_eq!(
            json!(format!("{}", style.font_weight.0)),
            computed["font-weight"],
            "{row}"
        );
        assert_eq!(
            json!(format!("{}px", style.font_size)),
            computed["font-size"],
            "{row}"
        );
        assert_eq!(
            json!(format!("{}px", style.margin_top.value())),
            computed["margin-top"],
            "{row}"
        );
        assert_eq!(
            json!(format!("{}px", style.margin_left.value())),
            computed["margin-left"],
            "{row}"
        );
        // Chromium gives each of these one value on every element.
        assert_eq!(computed["text-align"], "start", "{row}");
        assert_eq!(style.text_align, TextAlign::Start, "{row}");
        assert_eq!(computed["list-style-type"], "disc", "{row}");
        assert_eq!(style.list_style_type, ListStyleType::Disc, "{row}");
        assert_eq!(computed["white-space-collapse"], "collapse", "{row}");
        assert_eq!(style.white_space, WhiteSpace::Normal, "{row}");
        assert_eq!(computed["position"], "static", "{row}");
        assert_eq!(style.position, Position::Static, "{row}");
        element.remove().unwrap();
    }
    differences.dedup();
    // An outer `svg` keeps its inline-block box for now, and Div has no
    // `math` display.
    assert_eq!(
        differences,
        [
            "svg svg: inline inline-block",
            "mathml mi: block math inline",
            "mathml p: block math inline",
            "mathml b: block math inline",
            "mathml li: block math inline",
        ]
    );
}

/// The dialog methods belong to HTML's `dialog`, whatever another namespace
/// calls its elements.
#[test]
fn an_svg_dialog_has_no_dialog_methods() {
    let document = document();
    let dialog = Element::create_ns(&document, Namespace::Svg, "dialog").unwrap();
    document.body().append_child(&dialog).unwrap();
    assert!(matches!(
        dialog.show_modal(),
        Err(Error::InvalidArgument("not a dialog"))
    ));
    assert!(dialog.attributes().unwrap().is_empty());
}

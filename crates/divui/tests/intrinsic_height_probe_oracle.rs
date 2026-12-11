//! Boxes whose height is `min-content`, `max-content` or `fit-content`, and
//! whose content mixes block and inline children, against pinned Chromium
//! 147. Most are a `<dialog>`, whose user-agent height is `fit-content`.
//!
//! `tests/fidelity/fixtures/intrinsic-height-probe-v1` holds the cases and
//! Chromium's results (its README gives their provenance). Div has no HTML
//! parser, so each case is built here and its markup in the fixture is
//! checked against what is built. The test requires Chromium's height for
//! the target, and the top and height of each block child, exactly. Lines
//! have a fixed height, so these do not depend on the font.

use div::prelude::*;
use div::typed_style::{parse_literal, Float};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/intrinsic-height-probe-v1/cases.json");
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/intrinsic-height-probe-v1/chromium-linux.json");

/// Each compared case: its id, how the target is styled, how it opens, and
/// its children (`div:` and `span:` elements with text, `text:` a text node,
/// `ws` a newline and two spaces, `nl` a newline, `ib` an empty 20x30
/// inline-block span).
const BUILT: &[(&str, &str, &str, &str)] = &[
    ("M01", "dialog", "attr", "div:A|text:B"),
    ("M02", "dialog", "modal", "div:A|text:B"),
    ("M03", "dialog", "show", "div:A|text:B"),
    ("M04", "dialog", "attr", "span:B|div:A"),
    ("M05", "dialog", "attr", "div:A|span:B|div:C"),
    ("M06", "dialog", "attr", "div:A|ws|div:B"),
    ("M07", "dialog", "attr", "ws|div:A|ws|span:B|nl"),
    ("M08", "dialog", "attr", "div:A|div:B"),
    ("M09", "dialog", "attr", "text:B"),
    ("M10", "abs-padded:fit-content", "none", "div:A|text:B"),
    ("M11", "abs-padded:max-content", "none", "div:A|text:B"),
    ("M12", "abs-padded:min-content", "none", "div:A|text:B"),
    ("M13", "abs-padded:fit-content", "none", "div:A|div:B"),
    ("M14", "inline-block:max-content", "none", "div:A|text:B"),
    ("M15", "float:fit-content", "none", "div:A|text:B"),
    ("M16", "abs:fit-content", "none", "div:A|ib"),
    ("M17", "abs-40:max-content", "none", "div:A|text:BB BB BB"),
    ("M18", "abs-40:max-content", "none", "text:BB BB BB"),
];

/// The fixture cases the test leaves out: those with default fonts and form
/// controls.
const LEFT_OUT: &[&str] = &["F01", "F02", "F03", "F04"];

/// Cases that differ from Chromium, as (case, what differs). M16's line
/// holds a 30px inline-block, and its height is Chromium's line metrics
/// against Div's (div-layout, inline). Div measured it with Linux's fonts,
/// as Chromium did, so only Linux expects it.
const GAPS: &[(&str, &str)] = &[("M16", "height 54.5 (Chromium 55)")];

fn set(element: &Element, declarations: &str) {
    for declaration in declarations
        .split(';')
        .filter(|text| !text.trim().is_empty())
    {
        let (name, value) = declaration.split_once(':').unwrap();
        let property = StyleProperty::from_css_name(name.trim()).unwrap();
        element
            .set_property(property, parse_literal(property, value.trim()).unwrap())
            .unwrap();
    }
}

fn child(document: &Document, parent: &Element, tag: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn keyword(name: &str) -> LengthValue {
    LengthValue::Computed(match name {
        "fit-content" => Length::fit_content(),
        "max-content" => Length::max_content(),
        "min-content" => Length::min_content(),
        _ => panic!("{name}"),
    })
}

/// The markup the case's children make, as `cases.json` writes it.
fn markup(target: &str, children: &str) -> String {
    let inner: String = children
        .split('|')
        .map(|part| match part.split_once(':') {
            Some(("div", text)) => format!("<div>{text}</div>"),
            Some(("span", text)) => format!("<span>{text}</span>"),
            Some(("text", text)) => text.to_owned(),
            None if part == "ws" => "\n  ".to_owned(),
            None if part == "nl" => "\n".to_owned(),
            None if part == "ib" => {
                "<span style=\"display:inline-block;width:20px;height:30px\"></span>".to_owned()
            }
            _ => panic!("{part}"),
        })
        .collect();
    format!("{target}{inner}")
}

#[test]
fn intrinsic_heights_match_chromium() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["devicePixelRatio"], 1);
    assert_eq!(cases["stages"]["fixed"], "font:16px/20px sans-serif");
    let specs = cases["cases"].as_array().unwrap();
    let results = oracle["results"].as_array().unwrap();
    assert_eq!(specs.len(), results.len());
    let ids: Vec<&str> = specs.iter().map(|spec| spec[0].as_str().unwrap()).collect();
    let mut expected_ids: Vec<&str> = BUILT.iter().map(|case| case.0).collect();
    expected_ids.extend(LEFT_OUT);
    expected_ids.sort_unstable();
    let mut fixture_ids = ids.clone();
    fixture_ids.sort_unstable();
    assert_eq!(fixture_ids, expected_ids);

    let mut differences = Vec::new();
    for &(id, kind, open, children) in BUILT {
        let index = ids.iter().position(|other| *other == id).unwrap();
        let (spec, result) = (&specs[index], &results[index]);
        assert_eq!(result[0].as_str().unwrap(), id);
        assert_eq!(spec[1].as_str().unwrap(), "fixed", "{id}");
        assert_eq!(spec[2].as_str().unwrap(), open, "{id}");

        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        set(&body, "margin: 0px");
        let stage = child(&document, &body, "div");
        set(&stage, "font-size: 16px; line-height: 20px");
        let (style, height) = kind.split_once(':').unwrap_or((kind, ""));
        let (tag, opening) = match style {
            "dialog" => ("dialog", "<dialog id=\"t\">"),
            "abs-padded" => (
                "div",
                "<div id=\"t\" style=\"position:absolute;height:HEIGHT;padding:16px\">",
            ),
            "inline-block" => (
                "div",
                "<div id=\"t\" style=\"display:inline-block;height:HEIGHT\">",
            ),
            "float" => ("div", "<div id=\"t\" style=\"float:left;height:HEIGHT\">"),
            "abs" => (
                "div",
                "<div id=\"t\" style=\"position:absolute;height:HEIGHT\">",
            ),
            "abs-40" => (
                "div",
                "<div id=\"t\" style=\"position:absolute;width:40px;height:HEIGHT\">",
            ),
            _ => panic!("{kind}"),
        };
        let opening = if open == "attr" {
            opening.replace("<dialog id=\"t\">", "<dialog id=\"t\" open>")
        } else {
            opening.replace("HEIGHT", height)
        };
        let closing = format!("</{tag}>");
        assert_eq!(
            spec[3].as_str().unwrap(),
            markup(&opening, children) + &closing,
            "{id}: the built case differs from the fixture's markup"
        );

        let target = child(&document, &stage, tag);
        match style {
            "dialog" => {}
            "abs-padded" => set(&target, "position: absolute; padding: 16px"),
            "inline-block" => set(&target, "display: inline-block"),
            "float" => target.set_float(Float::Left).unwrap(),
            "abs" => set(&target, "position: absolute"),
            "abs-40" => set(&target, "position: absolute; width: 40px"),
            _ => unreachable!(),
        }
        if !height.is_empty() {
            target.set_height(keyword(height)).unwrap();
        }
        let mut blocks = Vec::new();
        for (position, part) in children.split('|').enumerate() {
            match part.split_once(':') {
                Some(("div", text)) => {
                    let element = child(&document, &target, "div");
                    element.set_text(text).unwrap();
                    blocks.push((position, element));
                }
                Some(("span", text)) => child(&document, &target, "span").set_text(text).unwrap(),
                Some(("text", text)) => {
                    target.create_text_child(text).unwrap();
                }
                None if part == "ib" => {
                    let element = child(&document, &target, "span");
                    set(&element, "display: inline-block; width: 20px; height: 30px");
                }
                _ => {
                    let text = if part == "nl" { "\n" } else { "\n  " };
                    target.create_text_child(text).unwrap();
                }
            }
        }
        match open {
            "attr" => target.set_attribute("open", "").unwrap(),
            "modal" => target.show_modal().unwrap(),
            "show" => target.show().unwrap(),
            _ => {}
        }

        let own = target.bounding_rect().unwrap().unwrap();
        let mut what = Vec::new();
        let expected_height = result[4].as_f64().unwrap();
        if own.height as f64 != expected_height {
            what.push(format!(
                "height {} (Chromium {expected_height})",
                own.height
            ));
        }
        // Chromium lists every element child; the block children are the
        // `div`s, in order.
        let chromium_blocks: Vec<&Value> = result[5]
            .as_array()
            .unwrap()
            .iter()
            .filter(|kid| kid[0] == "div")
            .collect();
        assert_eq!(chromium_blocks.len(), blocks.len(), "{id}");
        for ((_, element), kid) in blocks.iter().zip(chromium_blocks) {
            let rect = element.bounding_rect().unwrap().unwrap();
            let (top, block_height) = (kid[1].as_f64().unwrap(), kid[2].as_f64().unwrap());
            if (rect.y - own.y) as f64 != top || rect.height as f64 != block_height {
                what.push(format!(
                    "div at {} height {} (Chromium {top}, {block_height})",
                    rect.y - own.y,
                    rect.height
                ));
            }
        }
        if !what.is_empty() {
            differences.push(format!("{id}: {}", what.join("; ")));
        }
    }
    let expected: Vec<String> = GAPS
        .iter()
        .filter(|_| cfg!(target_os = "linux"))
        .map(|(id, what)| format!("{id}: {what}"))
        .collect();
    let differences: Vec<String> = differences
        .into_iter()
        .filter(|difference| {
            cfg!(target_os = "linux")
                || !GAPS
                    .iter()
                    .any(|(id, _)| difference.starts_with(&format!("{id}:")))
        })
        .collect();
    assert_eq!(
        differences, expected,
        "differences from Chromium other than the named gaps"
    );
}

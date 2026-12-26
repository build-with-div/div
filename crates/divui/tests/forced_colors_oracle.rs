//! The forced-colors-v1 oracle: what elements look like in the user's own
//! colours, against pinned Chromium 147.
//!
//! `tools/qualification/capture_forced_colors_oracle.py` records the system
//! colours Chromium emulates, the media queries that match and the computed
//! colours of small elements. Div gets the recorded palette.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{Color, ColorScheme, ForcedColors, Namespace, StyleColor, StylePreset};
use serde_json::Value;

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/forced-colors-v1/cases.json");
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/forced-colors-v1/chromium-linux.json");

/// Environment, element, property and why Div differs.
const KNOWN: &[(&str, &str, &str, &str)] = &[];

fn append(document: &Document, parent: &Element, node: &Value, in_svg: bool) {
    if let Some(text) = node.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let parts = node.as_array().unwrap();
    let tag = parts[0].as_str().unwrap();
    let svg = in_svg || tag == "svg";
    let element = if svg {
        Element::create_ns(document, Namespace::Svg, tag).unwrap()
    } else {
        Element::create(document, tag).unwrap()
    };
    for (name, value) in parts[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for child in &parts[2..] {
        append(document, &element, child, svg);
    }
    parent.append_child(&element).unwrap();
}

/// `rgb(1, 2, 3)` or `rgba(1, 2, 3, 0.5)` in bytes.
fn bytes(css: &str) -> Option<[u8; 4]> {
    let numbers = css.strip_prefix("rgba(").or(css.strip_prefix("rgb("))?;
    let mut channels = numbers
        .trim_end_matches(')')
        .split(',')
        .map(|number| number.trim().parse::<f32>().unwrap());
    let mut channel = || channels.next();
    let (red, green, blue) = (channel()?, channel()?, channel()?);
    let alpha = channel().unwrap_or(1.0);
    Some([red as u8, green as u8, blue as u8, (alpha * 255.0).round() as u8])
}

fn color(color: Color) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|channel| (channel * 255.0).round() as u8)
}

#[test]
fn elements_take_the_users_colours_where_chromium_does() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    for node in cases["body"].as_array().unwrap() {
        append(&document, &document.body(), node, false);
    }
    let mut failures = Vec::new();
    let mut used = vec![false; KNOWN.len()];
    let mut compared = 0;
    for environment in oracle["environments"].as_array().unwrap() {
        let name = environment["name"].as_str().unwrap();
        let system = |name: &str| {
            let [red, green, blue, _] = bytes(environment["system"][name].as_str().unwrap()).unwrap();
            [red, green, blue]
        };
        document
            .set_color_scheme(if environment["prefers-color-scheme"] == "dark" {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            })
            .unwrap();
        document
            .set_forced_colors((environment["forced-colors"] == "active").then(|| ForcedColors {
                canvas: system("Canvas"),
                canvas_text: system("CanvasText"),
                link_text: system("LinkText"),
                gray_text: system("GrayText"),
                highlight: system("Highlight"),
                highlight_text: system("HighlightText"),
                button_face: system("ButtonFace"),
                button_text: system("ButtonText"),
            }))
            .unwrap();
        let mut check = |id: &str, property: &str, ours: String, theirs: String| {
            compared += 1;
            let known = KNOWN
                .iter()
                .position(|(at, element, what, _)| (*at, *element, *what) == (name, id, property));
            if ours == theirs {
                return;
            }
            match known {
                Some(index) => used[index] = true,
                None => failures.push(format!("{name}: {id} {property}: Chromium {theirs}, Div {ours}")),
            }
        };
        let matching = environment["matches"].as_array().unwrap();
        for query in cases["queries"].as_array().unwrap() {
            let matches = document.match_media(query.as_str().unwrap()).unwrap().matches();
            check(
                query.as_str().unwrap(),
                "matches",
                matches.to_string(),
                matching.contains(query).to_string(),
            );
        }
        for (id, expected) in environment["elements"].as_object().unwrap() {
            let element = document.element_by_id(id).unwrap().unwrap();
            let style = element.computed_style().unwrap();
            let own = *style.color();
            let resolved = |value: &StyleColor| color(value.resolve(&own));
            for (property, ours) in [
                ("color", color(own)),
                ("background-color", color(*style.background_color())),
                ("border-top-color", resolved(style.border_top_color())),
                ("border-left-color", resolved(style.border_left_color())),
                ("column-rule-color", resolved(style.column_rule_color())),
                ("text-decoration-color", resolved(style.text_decoration_color())),
            ] {
                let theirs = bytes(expected[property].as_str().unwrap()).unwrap();
                check(id, property, format!("{ours:?}"), format!("{theirs:?}"));
            }
            for (property, ours) in [
                ("box-shadow", style.box_shadow().is_empty()),
                ("background-image", style.background_images().iter().all(Option::is_none)),
            ] {
                let theirs = expected[property] == "none";
                check(id, property, ours.to_string(), theirs.to_string());
            }
        }
    }
    for (index, used) in used.iter().enumerate() {
        if !used {
            failures.push(format!("{:?} no longer differs", KNOWN[index]));
        }
    }
    assert!(compared > 900, "{compared} compared");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

//! The named-colors-v1 oracle: Div knows the colour names pinned Chromium 147
//! knows, and where it knows them.
//!
//! `tools/qualification/capture_named_colors_oracle.py` gives every name of CSS
//! Color 4, two names that Chromium accepts outside CSS only, and names it makes
//! of a CSS name and a number to the `color` property, to a canvas's `fillStyle`
//! and to `<font color>`. Every name, accepted or not, has to have the same
//! outcome here.

use div::prelude::*;
use div::typed_style::{parse_value, Color, StyleColor, SvgPaintValue};
use div::{Namespace, StylePreset};
use serde_json::Value;

const WINDOWS: &str =
    include_str!("../../../tests/fidelity/fixtures/named-colors-v1/chromium-windows.json");
const LINUX: &str =
    include_str!("../../../tests/fidelity/fixtures/named-colors-v1/chromium-linux.json");
const MACOS: &str =
    include_str!("../../../tests/fidelity/fixtures/named-colors-v1/chromium-macos.json");

/// What Chromium on macOS computes otherwise than on Linux. Div has the values
/// of the system it runs on.
const MAC_SYSTEM_COLORS: [&str; 4] = [
    "highlight",
    "highlighttext",
    "selecteditem",
    "selecteditemtext",
];

/// Gap: these system colours have other values in Chromium on Windows than on
/// Linux in a light colour scheme, those of the user's Windows settings, and
/// `highlight` has another in a dark one too. Div has the values of Linux
/// there.
const WINDOWS_SYSTEM_COLORS: [&str; 9] = [
    "activetext",
    "buttonface",
    "buttonhighlight",
    "buttonshadow",
    "graytext",
    "highlight",
    "linktext",
    "threedface",
    "visitedtext",
];

/// `#rrggbb`, `rgb(r, g, b)`, `rgba(r, g, b, a)` or `color(srgb r g b)` as bytes.
fn bytes(css: &str) -> [u8; 4] {
    if let Some(body) = css.strip_prefix("color(srgb ") {
        let mut values = body
            .strip_suffix(')')
            .unwrap()
            .split(' ')
            .map(|part| (part.parse::<f64>().unwrap() * 255.0).round() as u8);
        let mut next = || values.next().unwrap();
        return [next(), next(), next(), 255];
    }
    if let Some(hex) = css.strip_prefix('#') {
        let value = u32::from_str_radix(hex, 16).unwrap();
        return (value << 8 | 0xff).to_be_bytes();
    }
    let body = css.split_once('(').unwrap().1.strip_suffix(')').unwrap();
    let mut values = body.split(", ").map(|part| part.parse::<f64>().unwrap());
    let mut next = || values.next();
    let [r, g, b] = [next(), next(), next()].map(|value| value.unwrap() as u8);
    [r, g, b, (next().unwrap_or(1.0) * 255.0).round() as u8]
}

fn color_bytes(color: Color) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|value| (value * 255.0).round() as u8)
}

fn document() -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
    )
    .unwrap();
    // For `<font color>`.
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
}

/// The computed colour of a new element with this attribute, in a parent whose
/// colour is `rgb(1, 2, 3)`.
fn child(document: &Document, scheme: &str, tag: &str, attribute: &str, value: &str) -> [u8; 4] {
    let parent = Element::create(document, "div").unwrap();
    parent
        .set_attribute(
            "style",
            &format!("color-scheme: {scheme}; color: rgb(1, 2, 3)"),
        )
        .unwrap();
    document.body().append_child(&parent).unwrap();
    let element = Element::create(document, tag).unwrap();
    parent.append_child(&element).unwrap();
    // A refused declaration may also be an error; it has no effect.
    let _ = element.set_attribute(attribute, value);
    color_bytes(*element.computed_style().unwrap().color())
}

/// The computed `color` after it is set to `value` in a `style` attribute.
/// Refused: the inherited colour, which `currentcolor` is too.
fn styled(document: &Document, scheme: &str, value: &str) -> Option<[u8; 4]> {
    let color = child(document, scheme, "div", "style", &format!("color: {value}"));
    (color != [1, 2, 3, 255] || value == "currentcolor").then_some(color)
}

/// The computed `fill` of a `<rect fill="value">`; black when it is refused.
fn svg_fill(document: &Document, value: &str) -> [u8; 4] {
    let root = Element::create_ns(document, Namespace::Svg, "svg").unwrap();
    document.body().append_child(&root).unwrap();
    let rect = Element::create_ns(document, Namespace::Svg, "rect").unwrap();
    root.append_child(&rect).unwrap();
    let _ = rect.set_attribute("fill", value);
    match rect.computed_style().unwrap().fill {
        SvgPaintValue::Color(StyleColor::Resolved(color)) => color_bytes(color),
        ref paint => panic!("{value}: {paint:?}"),
    }
}

/// The colours of `<table bgcolor="value">` and `<body text="value">`.
fn html_attributes(value: &str) -> [[u8; 4]; 2] {
    let document = document();
    let table = Element::create(&document, "table").unwrap();
    document.body().append_child(&table).unwrap();
    table.set_attribute("bgcolor", value).unwrap();
    document.body().set_attribute("text", value).unwrap();
    [
        color_bytes(*table.computed_style().unwrap().background_color()),
        color_bytes(*document.body().computed_style().unwrap().color()),
    ]
}

/// The outcomes of one name: light, dark, canvas, font.
fn div_outcomes(name: &str) -> [Option<[u8; 4]>; 4] {
    let document = document();
    [
        styled(&document, "light", name),
        styled(&document, "dark", name),
        canvas(name),
        Some(child(&document, "light", "font", "color", name)),
    ]
}

/// What `fillStyle` holds after it is set to `name`, unless it kept its colour.
fn canvas(name: &str) -> Option<[u8; 4]> {
    let read = ["#010203", "#040506"].map(|before| {
        let mut context = div_canvas::CanvasRenderingContext2D::new(1, 1).unwrap();
        context.set_current_color(Color::from_rgba8(1, 2, 3, 255));
        context.set_fill_style(before);
        context.set_fill_style(name);
        match context.fill_style() {
            div_canvas::CanvasStyleValue::Color(color) => bytes(&color),
            _ => panic!("{name} is a colour"),
        }
    });
    (read[0] == read[1]).then_some(read[0])
}

#[test]
fn colour_names_are_those_of_chromium() {
    let [linux, macos, windows]: [Value; 3] =
        [LINUX, MACOS, WINDOWS].map(|oracle| serde_json::from_str(oracle).unwrap());
    for oracle in [&linux, &macos, &windows] {
        assert_eq!(oracle["chromium"], "147.0.7727.50");
    }
    let here = if cfg!(target_os = "macos") {
        &macos
    } else {
        &linux
    };
    let names = here["names"].as_array().unwrap();
    // Chromium refuses every made-up name.
    let made_up: Vec<_> = names
        .iter()
        .filter(|case| case["lists"][0] == "made-up")
        .collect();
    assert_eq!(made_up.len(), 786);
    for case in made_up {
        for outcome in ["light", "dark", "canvas"] {
            assert!(case[outcome].is_null(), "{case}");
        }
    }
    let mut failures = Vec::new();
    for case in names {
        let name = case["name"].as_str().unwrap();
        let div = div_outcomes(name);
        for (outcome, div) in ["light", "dark", "canvas", "font"].into_iter().zip(div) {
            let chromium = case[outcome].as_str().map(bytes);
            if div != chromium {
                failures.push(format!(
                    "{name}, {outcome}: Chromium {chromium:?}, Div {div:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} outcomes of {} names differ\n{}",
        failures.len(),
        names.len(),
        failures.join("\n")
    );

    let names = linux["names"].as_array().unwrap();
    for (other, known) in [
        (&windows, WINDOWS_SYSTEM_COLORS.as_slice()),
        (&macos, MAC_SYSTEM_COLORS.as_slice()),
    ] {
        let other = other["names"].as_array().unwrap();
        assert_eq!(names.len(), other.len());
        let different: Vec<_> = names
            .iter()
            .zip(other)
            .filter(|(linux, other)| linux != other)
            .map(|(linux, _)| linux["name"].as_str().unwrap())
            .collect();
        let mut expected = known.to_vec();
        expected.sort_by_key(|name| names.iter().position(|case| case["name"] == *name));
        assert_eq!(different, expected);
    }
}

#[test]
fn every_entry_point_accepts_the_names_it_does_in_chromium() {
    let linux: Value = serde_json::from_str(LINUX).unwrap();
    for other in [WINDOWS, MACOS] {
        let other: Value = serde_json::from_str(other).unwrap();
        assert_eq!(linux["elsewhere"], other["elsewhere"]);
    }
    let document = document();
    for (name, outcomes) in linux["elsewhere"].as_object().unwrap() {
        let mut context = div_canvas::CanvasRenderingContext2D::new(1, 1).unwrap();
        let mixed = format!("color-mix(in srgb, {name}, {name})");
        let expected =
            |outcome: &str, refused: &str| outcomes[outcome].as_str().unwrap_or(refused).to_owned();
        assert_eq!(
            styled(&document, "light", &mixed),
            outcomes["css color-mix"].as_str().map(bytes),
            "{mixed}"
        );
        assert_eq!(
            svg_fill(&document, name),
            bytes(outcomes["svg fill attribute"].as_str().unwrap()),
            "{name}, fill"
        );
        assert_eq!(
            html_attributes(name),
            ["table bgcolor", "body text"]
                .map(|outcome| bytes(outcomes[outcome].as_str().unwrap())),
            "{name}, bgcolor and text"
        );
        let black = "#000000";
        let text = |value| match value {
            div_canvas::CanvasStyleValue::Color(color) => color,
            _ => panic!("{name} is a colour"),
        };
        for (value, outcome) in [
            (name, "fillStyle"),
            (name, "fillStyle, color-scheme dark"),
            (&mixed, "fillStyle color-mix"),
        ] {
            context.set_fill_style(black);
            context.set_fill_style(value);
            assert_eq!(
                text(context.fill_style()),
                expected(outcome, black),
                "{name}"
            );
        }
        context.set_stroke_style(name);
        assert_eq!(
            text(context.stroke_style()),
            expected("strokeStyle", black),
            "{name}"
        );
        context.set_shadow_color(name);
        assert_eq!(
            context.shadow_color(),
            expected("shadowColor", "rgba(0, 0, 0, 0)"),
            "{name}"
        );
        let stop = context
            .create_linear_gradient(0.0, 0.0, 1.0, 1.0)
            .unwrap()
            .add_color_stop(0.0, name);
        assert_eq!(stop.is_ok(), outcomes["addColorStop"] == true, "{name}");
        for (property, value, outcome) in [
            (
                StyleProperty::BorderTopColor,
                name.clone(),
                "css border-color",
            ),
            (
                StyleProperty::BoxShadow,
                format!("1px 1px {name}"),
                "css box-shadow",
            ),
            (
                StyleProperty::BackgroundImages,
                format!("linear-gradient({name}, red)"),
                "css linear-gradient",
            ),
        ] {
            assert_eq!(
                parse_value(property, &value).is_ok(),
                outcomes[outcome] == true,
                "{name}, {outcome}"
            );
        }
    }
}

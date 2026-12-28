//! The styles, boxes and hits of inline SVG against Chromium 147.0.7727.50:
//! `tests/fidelity/fixtures/inline-svg-v1`, captured by
//! `tools/qualification/capture_inline_svg_oracle.py`. Known differences are
//! listed in the test that finds them, and one that is gone fails too.

#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::typed_style::{
    parse_literal, AnimationOptions, Color, ComputedStyle, Easing, Length, LengthValue, StyleColor,
    StyleProperty, SvgPaintValue, SvgReference, Visibility,
};
use div::{Document, Element, Namespace};
use serde_json::Value;

#[path = "support/svg_markup.rs"]
mod svg_markup;
use svg_markup::append;

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/inline-svg-v1/cases.json");
const CHROMIUM: &str =
    include_str!("../../../tests/fidelity/fixtures/inline-svg-v1/chromium-linux.json");

/// Where an outer `svg` has another size in `inline-svg-sizes-v1`.
const SIZE_GAPS: &[&str] = &[
    // Half a pixel of its place.
    "vertical view-box-tall",
];

/// The same for `inline-svg-siblings-v1`, all in flex containers that stretch
/// the `svg` to a definite size.
const SIBLING_GAPS: &[&str] = &[
    // Size containment doesn't take the ratio of the `viewBox` away.
    "column contain",
    // A minimum in the cross axis counts instead of the stretched size.
    "column min-width",
    "column-height-stretch contain",
    "column-height-stretch min-width",
    "row-height contain",
    "row-height min-height",
];

/// The same for `inline-svg-places-v1`.
const PLACE_GAPS: &[&str] = &[
    // A maximum width in percent counts for the height only up to 300px.
    "col-auto float-maxpc",
    // An `svg` with vertical lines out of flow doesn't fill the height.
    "v-block abs",
    "v-block abs-after",
    "v-block abs-edges",
    "v-block abs-inset",
    "v-block abs-l",
    "v-block abs-lr",
    "v-block abs-max",
    "v-block abs-maxpc",
    "v-block abs-r",
    "v-block abs-ratio",
];

fn capture() -> (Value, Value) {
    let chromium: Value = serde_json::from_str(CHROMIUM).unwrap();
    assert_eq!(chromium["chromium"], "147.0.7727.50");
    (serde_json::from_str(CASES).unwrap(), chromium)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn document() -> Document {
    let document = Document::new(800, 600).unwrap();
    document
        .body()
        .set_attribute("style", "margin: 0; font-size: 16px")
        .unwrap();
    document
}

/// The capture's host element, with a style.
fn host(document: &Document, style: &str) -> Element {
    let host = Element::create(document, "div").unwrap();
    host.set_attribute("style", style).unwrap();
    document.body().append_child(&host).unwrap();
    host
}

fn svg(document: &Document, parent: &Element, name: &str, style: &str) -> Element {
    let element = Element::create_ns(document, Namespace::Svg, name).unwrap();
    if !style.is_empty() {
        element.set_attribute("style", style).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

/// A number as CSS serializes it, to six significant digits.
fn number(value: f32) -> String {
    let rounded: f64 = format!("{value:.5e}").parse().unwrap();
    format!("{rounded}")
}

fn length(value: Length) -> String {
    if value.is_fixed() {
        format!("{}px", number(value.value()))
    } else if value.is_percent() {
        format!("{}%", number(value.value()))
    } else if value.is_calculated() {
        format!(
            "calc({}% + {}px)",
            number(value.value()),
            number(value.calc_offset())
        )
    } else {
        "auto".to_owned()
    }
}

fn length_value(value: LengthValue) -> String {
    match value {
        LengthValue::Computed(value) => length(value),
        other => format!("{other:?}"),
    }
}

fn color(value: Color) -> String {
    let byte = |channel: f32| (channel * 255.0).round() as u8;
    let (r, g, b) = (byte(value.r), byte(value.g), byte(value.b));
    if value.a >= 1.0 {
        return format!("rgb({r}, {g}, {b})");
    }
    // The byte's fraction: two decimals where they name the byte, else three.
    let alpha = f32::from(byte(value.a)) / 255.0;
    let two = (alpha * 100.0).round() / 100.0;
    let alpha = if byte(two) == byte(alpha) {
        two
    } else {
        (alpha * 1000.0).round() / 1000.0
    };
    format!("rgba({r}, {g}, {b}, {alpha})")
}

/// Div's computed value of a property, as Chromium serializes it.
fn computed(style: &ComputedStyle, name: &str) -> String {
    let resolved = |value: StyleColor| color(value.resolve(&style.color));
    let paint = |value: &SvgPaintValue| -> String {
        let simple = |value: &SvgPaintValue| match value {
            SvgPaintValue::None => "none".to_owned(),
            SvgPaintValue::Color(value) => resolved(*value),
            SvgPaintValue::ContextFill => "context-fill".to_owned(),
            SvgPaintValue::ContextStroke => "context-stroke".to_owned(),
            SvgPaintValue::Server(_) => unreachable!("a fallback is not a reference"),
        };
        match value {
            SvgPaintValue::Server(server) => match &server.fallback {
                None => format!("url(\"{}\")", server.href),
                Some(fallback) => format!("url(\"{}\") {}", server.href, simple(fallback)),
            },
            other => simple(other),
        }
    };
    let reference = |value: &SvgReference| match value {
        SvgReference::None => "none".to_owned(),
        SvgReference::Url(url) => format!("url(\"{url}\")"),
        SvgReference::Shape(shape) => format!("{shape:?}"),
    };
    let debug = |value: &dyn std::fmt::Debug| format!("{value:?}").to_lowercase();
    match name {
        "color" => color(style.color),
        "fill" => paint(&style.fill),
        "stroke" => paint(&style.stroke),
        "opacity" => number(style.opacity),
        "fill-opacity" => number(style.fill_opacity),
        "stroke-opacity" => number(style.stroke_opacity),
        "stop-opacity" => number(style.stop_opacity),
        "stop-color" => resolved(style.stop_color),
        "fill-rule" => style.fill_rule.css_text().to_owned(),
        "clip-rule" => style.clip_rule.css_text().to_owned(),
        "stroke-width" => length(style.stroke_width),
        "stroke-linecap" => style.stroke_linecap.css_text().to_owned(),
        "stroke-linejoin" => style.stroke_linejoin.css_text().to_owned(),
        "stroke-miterlimit" => number(style.stroke_miterlimit),
        "stroke-dasharray" => {
            let dashes = &style.stroke_dasharray.0;
            if dashes.is_empty() {
                "none".to_owned()
            } else {
                let dashes: Vec<_> = dashes.iter().map(|dash| length_value(*dash)).collect();
                dashes.join(", ")
            }
        }
        "stroke-dashoffset" => length(style.stroke_dashoffset),
        "paint-order" => style.paint_order.css_text(),
        "vector-effect" => style.vector_effect.css_text().to_owned(),
        // Chromium writes these keywords in lowercase.
        "shape-rendering" => style.shape_rendering.css_text().to_lowercase(),
        "x" => length(style.svg_x),
        "y" => length(style.svg_y),
        "cx" => length(style.svg_cx),
        "cy" => length(style.svg_cy),
        "r" => length(style.svg_r),
        "rx" => length(style.svg_rx),
        "ry" => length(style.svg_ry),
        "width" => length(style.width),
        "height" => length(style.height),
        "font-size" => format!("{}px", number(style.font_size)),
        "text-anchor" => style.text_anchor.css_text().to_owned(),
        "dominant-baseline" => style.dominant_baseline.css_text().to_owned(),
        "clip-path" => reference(&style.clip_path),
        "mask-type" => style.mask_type.css_text().to_owned(),
        "marker-start" => reference(&style.marker_start),
        "marker-mid" => reference(&style.marker_mid),
        "marker-end" => reference(&style.marker_end),
        "visibility" => match style.visibility {
            Visibility::Visible => "visible".to_owned(),
            Visibility::Hidden => "hidden".to_owned(),
            Visibility::Collapse => "collapse".to_owned(),
        },
        "display" => debug(&style.display),
        "pointer-events" => debug(&style.pointer_events),
        other => panic!("no serialization for {other}"),
    }
}

/// Fails unless the differences are exactly the known ones.
fn check(what: &str, total: usize, found: Vec<(String, String)>, known: &[&str]) {
    eprintln!("{what}: {} of {total} match", total - found.len());
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    if names != known {
        for (name, difference) in &found {
            eprintln!("{name:?}: {difference}");
        }
        panic!("{what}: the differences are not the known ones");
    }
}

#[test]
fn initial_and_inherited_values_match_chromium() {
    let (cases, chromium) = capture();
    let document = document();
    let host = host(&document, text(&cases["context"]));
    let root = svg(&document, &host, "svg", "width: 200px; height: 100px");
    let group = svg(&document, &root, "g", text(&cases["inherited"]));
    let html = Element::create(&document, "div").unwrap();
    host.append_child(&html).unwrap();
    let mut found = Vec::new();
    let mut total = 0;
    for (kind, element) in [
        ("initial", svg(&document, &root, "path", "")),
        ("inherited", svg(&document, &group, "path", "")),
        ("html", html),
    ] {
        document.update_all().unwrap();
        let style = element.computed_style().unwrap();
        let expected = chromium["properties"][kind].as_array().unwrap();
        for (property, expected) in cases["properties"].as_array().unwrap().iter().zip(expected) {
            total += 1;
            let property = text(property);
            let actual = computed(&style, property);
            if actual != text(expected) {
                found.push((
                    format!("{kind} {property}"),
                    format!("{actual}, not {expected}"),
                ));
            }
        }
    }
    check("properties", total, found, &[]);
}

#[test]
fn attributes_and_declarations_match_chromium() {
    let (cases, chromium) = capture();
    let document = document();
    let host = host(&document, text(&cases["context"]));
    let root = svg(&document, &host, "svg", "width: 200px; height: 100px");
    let mut found = Vec::new();
    let mut total = 0;
    for row in chromium["values"].as_array().unwrap() {
        let [name, property, value, attribute, declaration, rule] =
            [0, 1, 2, 3, 4, 5].map(|index| text(&row[index]));
        // A computed style has no `cursor` to read.
        if property == "cursor" {
            continue;
        }
        let parent = svg(&document, &root, "g", text(&cases["inherited"]));
        for (way, expected) in [
            ("attribute", attribute),
            ("style", declaration),
            ("rule", rule),
        ] {
            let element = svg(&document, &parent, name, "");
            match way {
                "attribute" => element.set_attribute(property, value).unwrap(),
                "style" => element
                    .set_attribute("style", &format!("{property}: {value}"))
                    .unwrap(),
                // Rules are compiled, so a value is parsed as theirs are.
                _ => {
                    if value.starts_with("var(") || ["inherit", "initial", "unset"].contains(&value)
                    {
                        continue;
                    }
                    let property = StyleProperty::from_css_name(property).unwrap();
                    if let Ok(value) = parse_literal(property, value) {
                        element.set_property(property, value).unwrap();
                    }
                }
            }
            total += 1;
            document.update_all().unwrap();
            let mut actual = computed(&element.computed_style().unwrap(), property);
            // Chromium reports a `rect`'s used size, in a box of 200 by 100.
            if name == "rect" && matches!(property, "width" | "height") {
                actual = match (property, actual.as_str()) {
                    (_, "auto") => "0px".to_owned(),
                    ("width", "50%") => "100px".to_owned(),
                    _ => actual,
                };
            }
            if actual != expected {
                found.push((
                    format!("{way} {name} {property} {value}"),
                    format!("{actual}, not {expected}"),
                ));
            }
        }
        parent.remove().unwrap();
    }
    check(
        "values",
        total,
        found,
        &[
            // `calc()` in a list of dashes is not read from a style sheet yet.
            "rule path stroke-dasharray 5 calc(1px + 2px)",
            // The `style` attribute of an SVG element takes lengths without
            // a unit for more properties than a rule does.
            "style rect width 30",
            "style rect height 30",
            // Div computes a negative radius to zero, which paints the same.
            "attribute rect rx -4",
            "attribute circle r -5",
            "style path width 5",
            "style use width 5",
            "style g font-size 12",
        ],
    );
}

#[test]
fn outer_boxes_match_chromium() {
    let (cases, chromium) = capture();
    check_outer_boxes("boxes", (800, 600), &cases, &chromium, &[]);
}

/// `inline-svg-sizes-v1`: boxes around the `svg` that have no width of their
/// own, that shrink to it or that align it, and natural sizes of zero.
#[test]
fn outer_boxes_in_more_containers_match_chromium() {
    let cases = include_str!("../../../tests/fidelity/fixtures/inline-svg-sizes-v1/cases.json");
    let chromium =
        include_str!("../../../tests/fidelity/fixtures/inline-svg-sizes-v1/chromium-linux.json");
    let chromium: Value = serde_json::from_str(chromium).unwrap();
    assert_eq!(chromium["chromium"], "147.0.7727.50");
    let cases = serde_json::from_str(cases).unwrap();
    check_outer_boxes("sizes", (640, 360), &cases, &chromium, SIZE_GAPS);
}

/// `inline-svg-siblings-v1`: an `svg` beside another box, which it shares the
/// room of its container with.
#[test]
fn outer_boxes_beside_others_match_chromium() {
    let cases = include_str!("../../../tests/fidelity/fixtures/inline-svg-siblings-v1/cases.json");
    let chromium =
        include_str!("../../../tests/fidelity/fixtures/inline-svg-siblings-v1/chromium-linux.json");
    let chromium: Value = serde_json::from_str(chromium).unwrap();
    assert_eq!(chromium["chromium"], "147.0.7727.50");
    let cases = serde_json::from_str(cases).unwrap();
    check_outer_boxes("siblings", (640, 360), &cases, &chromium, SIBLING_GAPS);
}

/// `inline-svg-places-v1`: an `svg` that floats, is out of flow or has
/// automatic margins.
#[test]
fn outer_boxes_out_of_line_match_chromium() {
    let cases = include_str!("../../../tests/fidelity/fixtures/inline-svg-places-v1/cases.json");
    let chromium =
        include_str!("../../../tests/fidelity/fixtures/inline-svg-places-v1/chromium-linux.json");
    let chromium: Value = serde_json::from_str(chromium).unwrap();
    assert_eq!(chromium["chromium"], "147.0.7727.50");
    let cases = serde_json::from_str(cases).unwrap();
    check_outer_boxes("places", (640, 360), &cases, &chromium, PLACE_GAPS);
}

/// The boxes of the first `svg` of each markup in every container. A container
/// that is a list of styles is that many boxes in each other. A `b` after the
/// `svg` is an HTML element.
fn check_outer_boxes(
    what: &str,
    (width, height): (i32, i32),
    cases: &Value,
    chromium: &Value,
    known: &[&str],
) {
    let mut found = Vec::new();
    let mut total = 0;
    for (container, style) in cases["containers"].as_object().unwrap() {
        for (name, markup) in cases["svgs"].as_object().unwrap() {
            total += 1;
            let document = Document::new(width, height).unwrap();
            if let Some(page) = cases.get("page") {
                let element = document.document_element();
                element.set_attribute("style", text(page)).unwrap();
            }
            document
                .body()
                .set_attribute("style", "margin: 0; font-size: 16px")
                .unwrap();
            let mut styles = match style {
                Value::Array(styles) => styles.iter().map(text).collect(),
                style => vec![text(style)],
            }
            .into_iter();
            let host = host(&document, styles.next().unwrap());
            let mut inside = host.clone();
            for style in styles {
                let nested = Element::create(&document, "div").unwrap();
                nested.set_attribute("style", style).unwrap();
                inside.append_child(&nested).unwrap();
                inside = nested;
            }
            let (svgs, other) = text(markup)
                .split_once("<b style=\"")
                .unwrap_or((text(markup), ""));
            append(&document, &inside, svgs);
            if let Some((style, _)) = other.split_once('"') {
                let other = Element::create(&document, "b").unwrap();
                other.set_attribute("style", style).unwrap();
                inside.append_child(&other).unwrap();
            }
            document.update_all().unwrap();
            let outer = host.bounding_rect().unwrap().unwrap();
            let svg = inside.first_child().unwrap().unwrap();
            let rect = svg.bounding_rect().unwrap().unwrap();
            let actual = [
                rect.x - outer.x,
                rect.y - outer.y,
                rect.width,
                rect.height,
                outer.height,
            ];
            let expected: Vec<f32> = chromium["boxes"][container][name]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap() as f32)
                .collect();
            if actual[..] != expected[..] {
                found.push((
                    format!("{container} {name}"),
                    format!("{actual:?}, not {expected:?}"),
                ));
            }
        }
    }
    check(what, total, found, known);
}

#[test]
fn shape_rectangles_match_chromium() {
    let (cases, chromium) = capture();
    let mut found = Vec::new();
    let mut total = 0;
    for (index, markup) in cases["rects"].as_array().unwrap().iter().enumerate() {
        let document = document();
        let host = host(&document, "width: 300px");
        append(&document, &host, text(markup));
        document.update_all().unwrap();
        let origin = host.first_child().unwrap().unwrap();
        let origin = origin.bounding_rect().unwrap().unwrap();
        for (id, expected) in chromium["rects"][index].as_object().unwrap() {
            total += 1;
            let element = document.element_by_id(id).unwrap().unwrap();
            // Chromium gives an element without a box an empty rectangle.
            let actual = element.bounding_rect().unwrap().map_or([0.0; 4], |rect| {
                [
                    rect.x - origin.x,
                    rect.y - origin.y,
                    rect.width,
                    rect.height,
                ]
            });
            let expected: Vec<f32> = expected
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap() as f32)
                .collect();
            // Transforms of rotated boxes are rounded at other steps.
            if actual
                .iter()
                .zip(&expected)
                .any(|(actual, expected): (&f32, &f32)| (actual - expected).abs() > 1e-4)
            {
                found.push((
                    format!("{index} {id}"),
                    format!("{actual:?}, not {expected:?}"),
                ));
            }
        }
    }
    check("rectangles", total, found, &[]);
}

#[test]
fn hits_match_chromium() {
    let (cases, chromium) = capture();
    let mut found = Vec::new();
    let mut total = 0;
    for (index, case) in cases["hits"].as_array().unwrap().iter().enumerate() {
        let document = document();
        let host = host(&document, "width: 300px");
        append(&document, &host, text(&case[0]));
        let svg = host.first_child().unwrap().unwrap();
        let style = svg.get_attribute("style").unwrap().unwrap_or_default();
        svg.set_attribute("style", &format!("{style}; display: block"))
            .unwrap();
        document.update_all().unwrap();
        for (point, expected) in case[1]
            .as_array()
            .unwrap()
            .iter()
            .zip(chromium["hits"][index].as_array().unwrap())
        {
            total += 1;
            let [x, y] = [0, 1].map(|axis| point[axis].as_f64().unwrap() as f32);
            let hit = document.hit_test(x, y).unwrap();
            let actual = hit.and_then(|hit| hit.get_attribute("id").unwrap());
            if actual.as_deref() != expected.as_str() {
                found.push((
                    format!("{index} {x} {y}"),
                    format!("{actual:?}, not {expected}"),
                ));
            }
        }
    }
    check("hits", total, found, &[]);
}

/// `Element::transition`, which takes the end value. It starts a transition
/// for any pair, so the captured pairs that start none
/// are left out.
#[test]
fn transitions_match_chromium() {
    let (cases, chromium) = capture();
    let mut found = Vec::new();
    let mut total = 0;
    for (case, expected) in cases["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .zip(chromium["transitions"].as_array().unwrap())
    {
        let Some(expected) = expected.as_array() else {
            continue;
        };
        total += 1;
        let [name, property, from, to] = [0, 1, 2, 3].map(|part| text(&case[part]));
        let document = document();
        let host = host(&document, text(&cases["context"]));
        let root = svg(&document, &host, "svg", "width: 200px; height: 100px");
        let element = svg(&document, &root, name, &format!("{property}: {from}"));
        document.begin_frame(0.0).unwrap();
        let key = StyleProperty::from_css_name(property).unwrap();
        let options = AnimationOptions {
            duration_ms: 1000.0,
            easing: Easing::Linear,
            ..AnimationOptions::default()
        };
        element
            .transition(key, parse_literal(key, to).unwrap(), options)
            .unwrap();
        for (time, expected) in [250.0, 750.0].into_iter().zip(expected) {
            document.begin_frame(time).unwrap();
            let actual = computed(&element.computed_style().unwrap(), property);
            if actual != text(expected) {
                found.push((
                    format!("{property} {from} {to} {time}"),
                    format!("{actual}, not {expected}"),
                ));
            }
        }
    }
    check("transitions", total, found, &[]);
}

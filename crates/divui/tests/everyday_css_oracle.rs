//! The everyday-css-v1 oracle: a declaration an app developer writes in a
//! `style` attribute computes to what pinned Chromium 147 computes.
//!
//! `tools/qualification/capture_everyday_css_oracle.py` recorded, for each
//! case of `tests/fidelity/fixtures/everyday-css-v1/cases.json`, whether
//! Chromium accepts the declaration and which computed values change with it.
//! This test gives one element the case and another one Chromium's computed
//! values, and compares every property of the two; what changes in Chromium
//! must also change in Div. Chromium writes six digits, so numbers may differ
//! by that much. The cases Div reads otherwise are listed in `div-gaps.json`
//! with the reason, and the test fails when that list is out of date in
//! either direction.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::BTreeSet;

use div::typed_style::{
    parse_style_attribute, value_from_computed, BorderStyle, PROPERTY_METADATA,
};
use div::{ComputedStyle, Document, Element, StyleProperty};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/everyday-css-v1/chromium-linux.json");
/// The same on a Mac, where system colours and the initial font are others.
/// The test has Linux's fonts on every system, so only the colours are
/// compared with this.
const ON_A_MAC: &str =
    include_str!("../../../tests/fidelity/fixtures/everyday-css-v1/chromium-macos.json");
const CASES: &str = include_str!("../../../tests/fidelity/fixtures/everyday-css-v1/cases.json");
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/everyday-css-v1/div-gaps.json");

/// Names the capture also lists beside their longhands.
const SHORTHANDS: &[&str] = &[
    "animation",
    "background",
    "border",
    "border-block",
    "border-block-color",
    "border-block-end",
    "border-bottom",
    "border-inline",
    "border-inline-start",
    "border-inline-style",
    "border-inline-width",
    "border-left",
    "border-radius",
    "border-right",
    "border-top",
    "columns",
    "container",
    "font",
    "font-synthesis",
    "font-variant",
    "grid",
    "grid-area",
    "grid-column",
    "grid-row",
    "grid-template",
    "inset-block",
    "inset-inline",
    "margin-block",
    "margin-inline",
    "overflow",
    "overscroll-behavior",
    "padding-block",
    "padding-inline",
    "scroll-margin",
    "scroll-margin-inline",
    "scroll-padding",
    "text-box",
    "text-decoration",
    "text-emphasis",
    "text-wrap",
    "transition",
    "white-space",
    "word-wrap",
];

/// Longhands Div has no property for, and what holds them: the whole value,
/// which the capture lists too, or the physical property.
const HELD_ELSEWHERE: &[&str] = &[
    "border-image-outset",
    "border-image-repeat",
    "border-image-slice",
    "border-image-source",
    "border-image-width",
    "contain-intrinsic-block-size",
    "contain-intrinsic-inline-size",
    "mask-mode",
    "-webkit-mask-position-x",
    "-webkit-mask-position-y",
    "overflow-block",
    "overflow-inline",
    // The same as `text-decoration-line`.
    "-webkit-text-decorations-in-effect",
];

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

struct Page {
    element: Element,
    _document: Document,
}

impl Page {
    fn new() -> Self {
        let document = Document::new(640, 360).unwrap();
        // The capture resolves rlh against a 19px root line.
        if cfg!(target_os = "macos") {
            document
                .document_element()
                .set_attribute("style", "line-height:19px")
                .unwrap();
        }
        let parent = Element::create(&document, "div").unwrap();
        let context = json(CASES)["context"].as_str().unwrap().to_owned();
        parent.set_attribute("style", &context).unwrap();
        document.body().append_child(&parent).unwrap();
        let element = Element::create(&document, "div").unwrap();
        parent.append_child(&element).unwrap();
        Self {
            element,
            _document: document,
        }
    }

    fn compute(&self, style: &str) -> ComputedStyle {
        self.element.set_attribute("style", style).unwrap();
        self.element.computed_style().unwrap()
    }
}

/// Whether two values print alike but for the seventh digit of a number.
fn alike(one: &str, two: &str) -> bool {
    fn split(text: &str) -> (String, Vec<f64>) {
        let mut shape = String::new();
        let mut numbers = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let negative = rest[..start].ends_with('-');
            shape.push_str(rest[..start].strip_suffix('-').unwrap_or(&rest[..start]));
            shape.push('#');
            rest = &rest[start..];
            let end = rest
                .char_indices()
                .find(|&(index, c)| {
                    !(c.is_ascii_digit()
                        || c == '.'
                        || c == 'e'
                            && rest[index + 1..]
                                .starts_with(|c: char| c == '-' || c.is_ascii_digit())
                        || c == '-' && rest[..index].ends_with('e'))
                })
                .map_or(rest.len(), |(index, _)| index);
            let number: f64 = rest[..end].parse().unwrap_or(f64::NAN);
            numbers.push(if negative { -number } else { number });
            rest = &rest[end..];
        }
        shape.push_str(rest);
        (shape, numbers)
    }
    if one == two {
        return true;
    }
    // A colour in six digits is within a hundredth of an 8-bit step.
    let precision = if one.contains("Color {") { 4e-5 } else { 6e-6 };
    let ((shape_one, one), (shape_two, two)) = (split(one), split(two));
    shape_one == shape_two
        && one.len() == two.len()
        && one
            .iter()
            .zip(&two)
            .all(|(one, two)| (one - two).abs() <= precision * one.abs().max(two.abs()).max(1.0))
}

/// Every property's value, in one form where Chromium's computed value does
/// not tell two of Div's apart.
fn values(style: &ComputedStyle) -> Vec<(StyleProperty, String)> {
    let current = format!("Resolved({:?})", style.color());
    PROPERTY_METADATA
        .iter()
        .filter(|metadata| !SHORTHANDS.contains(&metadata.css_name))
        // The capture's element has no box, so its `transform` is `none`.
        .filter(|metadata| metadata.property != StyleProperty::Transform)
        .map(|metadata| {
            let property = metadata.property;
            let mut value = format!("{:?}", value_from_computed(style, property));
            // The used colour.
            value = value.replace("CurrentColor", &current);
            if property == StyleProperty::CaretColor {
                value = value.replace("None", &format!("Some({current})"));
            }
            // A number is a length for the element.
            if let Some(number) = value.strip_prefix("Renderer(LineHeight(Number(") {
                let number: f32 = number.trim_end_matches(')').parse().unwrap();
                value = format!(
                    "Renderer(LineHeight(Length({:?})))",
                    number * style.font_size()
                );
            }
            // A border without a style has no width.
            let line = [
                (StyleProperty::BorderTopWidth, style.border_top_style()),
                (StyleProperty::BorderRightWidth, style.border_right_style()),
                (
                    StyleProperty::BorderBottomWidth,
                    style.border_bottom_style(),
                ),
                (StyleProperty::BorderLeftWidth, style.border_left_style()),
            ]
            .into_iter()
            .find(|(side, _)| {
                *side == property
                    || property.physical(*style.writing_mode(), *style.direction()) == Some(*side)
            });
            if line.is_some_and(|(_, line)| matches!(line, BorderStyle::None | BorderStyle::Hidden))
            {
                value = "no line".to_owned();
            }
            if LAYERS.contains(&metadata.css_name) {
                value = String::new();
            }
            if property == StyleProperty::BackgroundImages {
                value = layers(style);
            }
            if let Some((_, initial)) = MASK_LAYERS.iter().find(|row| row.0 == metadata.css_name) {
                // As long as the list of images, like those of the
                // background; no case here has more than one mask.
                value = value.replace(&format!("[{initial}]"), "[]");
            }
            if property == StyleProperty::ClipPath {
                value = spaced_path(&value);
            }
            (property, value)
        })
        .collect()
}

/// The lists of the background's layers. Each is as long as the list of
/// images: Chromium cuts a longer one and repeats a shorter one.
const LAYERS: &[&str] = &[
    "background-attachment-layers",
    "background-blend-mode",
    "background-clip-layers",
    "background-image",
    "background-origin",
    "background-position-x",
    "background-position-y",
    "background-repeat",
    "background-size",
];

/// The lists of a mask's layers and their initial values.
const MASK_LAYERS: &[(&str, &str)] = &[
    ("mask-clip", "BorderBox"),
    ("mask-composite", "Add"),
    ("mask-origin", "BorderBox"),
    ("mask-position", "(Percent(0.0), Percent(0.0))"),
    ("mask-repeat", "(Repeat, Repeat)"),
    ("mask-size", "Auto"),
];

/// A value with the data of a `path()` as Chromium writes it: a space around
/// each letter.
fn spaced_path(value: &str) -> String {
    let Some((before, rest)) = value.split_once("data: \"") else {
        return value.to_owned();
    };
    let (data, after) = rest.split_once('"').unwrap();
    let data: String = data
        .chars()
        .flat_map(|c| match c {
            c if c.is_ascii_alphabetic() => vec![' ', c, ' '],
            c => vec![c],
        })
        .collect();
    let data: Vec<_> = data.split_whitespace().collect();
    format!("{before}data: \"{}\"{after}", data.join(" "))
}

fn layers(style: &ComputedStyle) -> String {
    fn nth<T: std::fmt::Debug>(list: &[T], index: usize, initial: &str) -> String {
        if list.is_empty() {
            return initial.to_owned();
        }
        format!("{:?}", list[index % list.len()])
    }
    (0..style.background_images().len().max(1))
        .map(|index| {
            format!(
                "{} at {} {}, size {}, repeat {}, origin {}, clip {}, attachment {}, blend {}; ",
                nth(style.background_images(), index, "None"),
                nth(style.background_position_x(), index, "Percent(0.0)"),
                nth(style.background_position_y(), index, "Percent(0.0)"),
                nth(style.background_sizes(), index, "Auto"),
                nth(style.background_repeats(), index, "(Repeat, Repeat)"),
                nth(style.background_origins(), index, "PaddingBox"),
                nth(style.background_clips(), index, "BorderBox"),
                nth(style.background_attachments(), index, "Scroll"),
                nth(style.background_blend_modes(), index, "Normal"),
            )
        })
        .collect()
}

/// How Div differs from Chromium in one case: a kind, and what to look at.
fn difference(
    page: &Page,
    default: &[(StyleProperty, String)],
    text: &str,
    expected: &serde_json::Value,
) -> Option<(&'static str, String)> {
    let parsed = parse_style_attribute(text);
    let Some(expected) = expected.as_object() else {
        return (!parsed.declarations.is_empty()).then(|| ("accepted", String::new()));
    };
    if parsed.declarations.is_empty() {
        return Some(("rejected", format!("{:?}", parsed.dropped)));
    }
    // The cursor is no part of a computed style; the two texts read alike.
    if text.starts_with("cursor:") {
        let chromium = format!(
            "cursor: {}",
            expected
                .get("cursor")
                .map_or("auto", |value| value.as_str().unwrap())
        );
        let read = |text: &str| parse_style_attribute(text).declarations[0].value.clone();
        // Of an image and its stand-in, Div keeps the stand-in.
        let chromium = chromium.replace(char::is_control, "");
        return (read(text) != read(&chromium)).then(|| ("computed", chromium));
    }
    let div = values(&page.compute(text));
    let mut chromium = String::new();
    let mut unread = Vec::new();
    for (name, value) in expected {
        let value = value.as_str().unwrap();
        // A computed value no shorthand can write is empty; the longhands
        // have it.
        if value.is_empty()
            || SHORTHANDS.contains(&&**name)
            || HELD_ELSEWHERE.contains(&&**name)
            || name.starts_with("-webkit-") && expected.contains_key(&name["-webkit-".len()..])
        {
            continue;
        }
        let text = format!("{name}: {value}");
        let parsed = parse_style_attribute(&text);
        if parsed.dropped.is_empty() && !parsed.declarations.is_empty() {
            chromium.push_str(&text);
            chromium.push(';');
        } else {
            unread.push(text);
        }
    }
    let chromium_values = values(&page.compute(&chromium));
    // Chromium's own values must do something: a property Div only parses
    // would make two equal elements.
    if !chromium.is_empty() && chromium_values == default {
        unread.push("Div computes nothing".to_owned());
    }
    let mut wrong: Vec<_> = div
        .into_iter()
        .zip(chromium_values)
        .filter(|((_, div), (_, chromium))| !alike(div, chromium))
        .map(|((property, div), (_, chromium))| {
            format!(
                "{}: Chromium {chromium}, Div {div}",
                property.metadata().css_name
            )
        })
        .collect();
    wrong.extend(unread);
    (!wrong.is_empty()).then(|| ("computed", wrong.join("; ")))
}

#[test]
fn everyday_declarations_compute_as_in_chromium() {
    let mut oracle = json(ORACLE);
    if cfg!(target_os = "macos") {
        let mut mac = json(ON_A_MAC);
        assert_eq!(mac["chromium"], oracle["chromium"]);
        assert_eq!(mac["cases_sha256"], oracle["cases_sha256"]);
        oracle["properties"]["color"] = mac["properties"]["color"].take();
        oracle["blocks"] = mac["blocks"].take();
    }
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let gaps: BTreeSet<(String, String)> = json(GAPS)
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|gap| {
            assert!(gap["reason"].is_string());
            let kind = gap["kind"].as_str().unwrap().to_owned();
            let cases: Vec<String> = serde_json::from_value(gap["cases"].clone()).unwrap();
            cases.into_iter().map(move |case| (kind.clone(), case))
        })
        .collect();
    let page = Page::new();
    let default = values(&page.compute(""));
    let mut found = BTreeSet::new();
    let mut report = Vec::new();
    let mut compared = 0;
    let properties = oracle["properties"].as_object().unwrap();
    let cases = properties
        .iter()
        .flat_map(|(name, rows)| {
            rows.as_array().unwrap().iter().map(move |row| {
                let text = format!("{name}: {}", row[0].as_str().unwrap());
                (text, &row[1])
            })
        })
        .chain(
            oracle["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| (row[0].as_str().unwrap().to_owned(), &row[1])),
        );
    for (text, expected) in cases {
        // The height of the initial font's line, which is another font on
        // Windows.
        if cfg!(windows) && text.contains("rlh") {
            continue;
        }
        compared += 1;
        if let Some((kind, detail)) = difference(&page, &default, &text, expected) {
            let gap = (kind.to_owned(), text);
            if !gaps.contains(&gap) {
                report.push(format!("{kind}\t{}\t{detail}", gap.1));
            }
            found.insert(gap);
        }
    }
    assert!(
        report.is_empty(),
        "{} of {compared} cases differ:\n{}",
        report.len(),
        report.join("\n")
    );
    let closed: Vec<_> = gaps.difference(&found).collect();
    assert!(closed.is_empty(), "no longer gaps: {closed:#?}");
}

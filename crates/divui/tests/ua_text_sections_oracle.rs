//! The text-and-sections part of the browser preset's sheet against pinned
//! Chromium 147's default style for the same elements.
//!
//! `tools/qualification/capture_ua_sheet_oracle.py` records, for each case in
//! `tests/fidelity/fixtures/ua-text-sections-v1/`, every longhand whose
//! computed value differs from an unknown `x-ref` element beside it, with
//! pinned Linux Chromium. This test builds each element (inside its case's
//! ancestors, if any) under `StylePreset::BROWSER` beside an `x-ref` and
//! checks every longhand Div models:
//!
//! - where Chromium's value differs from `x-ref`'s, Div's must equal it;
//! - where it does not, Div's must equal Div's own `x-ref`.
//!
//! The differences that remain, and the longhands this test does not compare,
//! are listed exactly in `KNOWN_DIFFERENCES` and `NOT_COMPARED`, so a change
//! in either fails here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use div::prelude::*;
use div::typed_style::{
    Color, FontFamily, FontStyleEnum, Length, LineHeight, StyleColor, TextDecorationLine,
};
use div::{ComputedStyle, StylePreset};

/// The longhands this test compares: the ones the part's rules set, and the
/// ones Chromium's user-agent style changes for these elements.
const MODELLED: &[&str] = &[
    "background-color",
    "border-bottom-color",
    "border-bottom-style",
    "border-bottom-width",
    "border-left-color",
    "border-left-style",
    "border-left-width",
    "border-right-color",
    "border-right-style",
    "border-right-width",
    "border-top-color",
    "border-top-style",
    "border-top-width",
    "color",
    "display",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "line-height",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "overflow-x",
    "overflow-y",
    "text-decoration-color",
    "text-decoration-line",
    "text-decoration-style",
    "text-wrap-mode",
    "vertical-align",
    "white-space-collapse",
];

/// `(case, longhand)` pairs where Div's value differs from Chromium's, each
/// with its cause.
const KNOWN_DIFFERENCES: &[(&str, &str, &str)] = &[
    (
        "b",
        "font-weight",
        "Div's value parser does not read `font-weight: bolder` yet (engine)",
    ),
    (
        "big",
        "font-size",
        "Div's value parser does not read `font-size: larger` yet (engine)",
    ),
    (
        "code",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "hr-color",
        "background-color",
        "hr's `color` attribute maps to presentational hints Div does not have",
    ),
    (
        "hr-color",
        "border-bottom-color",
        "hr's `color` attribute maps to presentational hints Div does not have",
    ),
    (
        "hr-color",
        "border-left-color",
        "hr's `color` attribute maps to presentational hints Div does not have",
    ),
    (
        "hr-color",
        "border-right-color",
        "hr's `color` attribute maps to presentational hints Div does not have",
    ),
    (
        "hr-color",
        "border-top-color",
        "hr's `color` attribute maps to presentational hints Div does not have",
    ),
    (
        "hr-noshade",
        "background-color",
        "hr's `noshade` attribute maps to presentational hints Div does not have",
    ),
    (
        "kbd",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "listing",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "listing",
        "margin-bottom",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "listing",
        "margin-top",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "plaintext",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "plaintext",
        "margin-bottom",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "plaintext",
        "margin-top",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "pre",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "pre",
        "margin-bottom",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "pre",
        "margin-top",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "pre-wrap",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "pre-wrap",
        "margin-bottom",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "pre-wrap",
        "margin-top",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "samp",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "small",
        "font-size",
        "Div's value parser does not read `font-size: smaller` yet (engine)",
    ),
    (
        "strong",
        "font-weight",
        "Div's value parser does not read `font-weight: bolder` yet (engine)",
    ),
    (
        "sub",
        "font-size",
        "Div's value parser does not read `font-size: smaller` yet (engine)",
    ),
    (
        "sup",
        "font-size",
        "Div's value parser does not read `font-size: smaller` yet (engine)",
    ),
    (
        "tt",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "xmp",
        "font-size",
        "monospace text at `font-size: medium` is 13px in Chromium (a font default, not a sheet rule)",
    ),
    (
        "xmp",
        "margin-bottom",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
    (
        "xmp",
        "margin-top",
        "1em of 13px monospace text (a font default, not a sheet rule)",
    ),
];

/// Longhands where Chromium's default differs from `x-ref` in some case but
/// this test does not compare, each with the reason.
const NOT_COMPARED: &[(&str, &str)] = &[
    ("-webkit-text-decorations-in-effect", "derived from text-decoration-line, which is compared"),
    ("-webkit-text-fill-color", "currentcolor, resolved to color, which is compared"),
    ("-webkit-text-stroke-color", "currentcolor, resolved to color, which is compared"),
    ("block-size", "html and body only: a used size, which document_root_oracle.rs compares at a 640x360 viewport"),
    ("border-block-end-color", "logical name of a compared physical longhand"),
    ("border-block-end-style", "logical name of a compared physical longhand"),
    ("border-block-end-width", "logical name of a compared physical longhand"),
    ("border-block-start-color", "logical name of a compared physical longhand"),
    ("border-block-start-style", "logical name of a compared physical longhand"),
    ("border-block-start-width", "logical name of a compared physical longhand"),
    ("border-inline-end-color", "logical name of a compared physical longhand"),
    ("border-inline-end-style", "logical name of a compared physical longhand"),
    ("border-inline-end-width", "logical name of a compared physical longhand"),
    ("border-inline-start-color", "logical name of a compared physical longhand"),
    ("border-inline-start-style", "logical name of a compared physical longhand"),
    ("border-inline-start-width", "logical name of a compared physical longhand"),
    ("caret-color", "currentcolor, resolved to color, which is compared"),
    ("column-rule-color", "currentcolor, resolved to color, which is compared"),
    ("height", "html and body only: a used size, which document_root_oracle.rs compares at a 640x360 viewport"),
    ("inline-size", "html and body only: a used size, which document_root_oracle.rs compares at a 640x360 viewport"),
    ("margin-block-end", "logical name of a compared physical longhand"),
    ("margin-block-start", "logical name of a compared physical longhand"),
    ("margin-inline-end", "logical name of a compared physical longhand"),
    ("margin-inline-start", "logical name of a compared physical longhand"),
    ("outline-color", "currentcolor, resolved to color, which is compared"),
    ("overflow-block", "logical name of a compared physical longhand"),
    ("overflow-inline", "logical name of a compared physical longhand"),
    ("perspective-origin", "html and body only: half the used size, which document_root_oracle.rs compares"),
    ("text-align", "center's -webkit-center: the section states center's alignment in prose, not as a rule of this part"),
    ("text-decoration", "shorthand of the compared text-decoration longhands"),
    ("text-emphasis-color", "currentcolor, resolved to color, which is compared"),
    ("transform-origin", "html and body only: half the used size, which document_root_oracle.rs compares"),
    ("unicode-bidi", "15.3.5 Bidirectional text, which this part leaves out"),
    ("view-transition-name", "html only: the root's view transition name, which Div does not model"),
    ("width", "html and body only: a used size, which document_root_oracle.rs compares at a 640x360 viewport"),
];

/// Cases that are the document's own elements: each is compared in a
/// document of its own, with an `x-ref` in the body beside the content.
const DOCUMENT_ELEMENTS: &[&str] = &["html", "body"];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/ua-text-sections-v1")
}

fn oracle() -> serde_json::Value {
    let path = fixtures().join("chromium-linux.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// `InlineBlock` as `inline-block`: Div's unit variants in CSS spelling.
fn kebab(debug: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for (index, ch) in format!("{debug:?}").chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn number(value: f32) -> String {
    let text = format!("{value}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

fn color(color: Color) -> String {
    let [r, g, b, a] =
        [color.r, color.g, color.b, color.a].map(|channel| (channel * 255.0).round() as u8);
    if a == 255 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {})", number(f32::from(a) / 255.0))
    }
}

fn style_color(style: &ComputedStyle, value: StyleColor) -> String {
    match value {
        StyleColor::Resolved(value) => color(value),
        StyleColor::CurrentColor => color(style.color),
    }
}

fn length(value: Length) -> String {
    if value.is_auto() {
        "auto".to_owned()
    } else {
        assert!(value.is_fixed(), "{value:?} is not a px length");
        format!("{}px", number(value.value()))
    }
}

/// Div's computed value of `name`, spelt as `getComputedStyle` spells it.
fn div_value(style: &ComputedStyle, name: &str) -> String {
    let border_width = |width: i32| format!("{width}px");
    match name {
        "background-color" => color(style.background_color),
        "border-top-color" => style_color(style, style.border_top_color),
        "border-right-color" => style_color(style, style.border_right_color),
        "border-bottom-color" => style_color(style, style.border_bottom_color),
        "border-left-color" => style_color(style, style.border_left_color),
        "border-top-style" => kebab(style.border_top_style),
        "border-right-style" => kebab(style.border_right_style),
        "border-bottom-style" => kebab(style.border_bottom_style),
        "border-left-style" => kebab(style.border_left_style),
        "border-top-width" => border_width(style.border_top_width),
        "border-right-width" => border_width(style.border_right_width),
        "border-bottom-width" => border_width(style.border_bottom_width),
        "border-left-width" => border_width(style.border_left_width),
        "color" => color(style.color),
        "display" => kebab(style.display),
        "font-family" => style
            .font_family
            .families
            .iter()
            .map(|family| match family {
                FontFamily::Generic(generic) => kebab(generic),
                FontFamily::Named(name) if name.contains(' ') => format!("\"{name}\""),
                FontFamily::Named(name) => name.clone(),
            })
            .collect::<Vec<_>>()
            .join(", "),
        "font-size" => format!("{}px", number(style.font_size)),
        "font-style" => match style.font_style {
            FontStyleEnum::Oblique(angle) => format!("oblique {}deg", number(angle)),
            other => kebab(other),
        },
        "font-weight" => number(style.font_weight.0),
        "line-height" => match style.line_height {
            LineHeight::Normal => "normal".to_owned(),
            LineHeight::Number(value) => number(value),
            LineHeight::Length(value) => format!("{}px", number(value)),
            LineHeight::Percentage(value) => format!("{}%", number(value)),
        },
        "margin-top" => length(style.margin_top),
        "margin-right" => length(style.margin_right),
        "margin-bottom" => length(style.margin_bottom),
        "margin-left" => length(style.margin_left),
        "overflow-x" => kebab(style.overflow_x),
        "overflow-y" => kebab(style.overflow_y),
        "text-decoration-color" => style_color(style, style.text_decoration_color),
        "text-decoration-line" => {
            let line = style.text_decoration_line;
            let names: Vec<&str> = [
                (TextDecorationLine::UNDERLINE, "underline"),
                (TextDecorationLine::OVERLINE, "overline"),
                (TextDecorationLine::LINE_THROUGH, "line-through"),
            ]
            .into_iter()
            .filter(|(bit, _)| line.0 & bit.0 != 0)
            .map(|(_, name)| name)
            .collect();
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(" ")
            }
        }
        "text-decoration-style" => kebab(style.text_decoration_style),
        "text-wrap-mode" => kebab(style.text_wrap_mode),
        "vertical-align" => kebab(style.vertical_align),
        "white-space-collapse" => kebab(style.white_space_collapse),
        other => panic!("no Div value for `{other}`"),
    }
}

/// Chromium serializes lengths to at most 6 significant digits; a Div length
/// is the same value when it prints the same at Chromium's precision.
fn same(chromium: &str, div: &str) -> bool {
    if chromium == div {
        return true;
    }
    let (Some(a), Some(b)) = (chromium.strip_suffix("px"), div.strip_suffix("px")) else {
        return false;
    };
    let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) else {
        return false;
    };
    let decimals = chromium
        .strip_suffix("px")
        .unwrap()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    format!("{a:.decimals$}") == format!("{b:.decimals$}")
}

fn document() -> Document {
    let document = Document::with_font_collection(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
}

fn element(
    document: &Document,
    parent: &Element,
    tag: &str,
    attributes: &BTreeMap<String, String>,
) -> Element {
    let element = Element::create(document, tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    element.create_text_child("x").unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// The case's ancestors, outermost first, under the body; returns the
/// innermost (or the body).
fn ancestors(document: &Document, names: &[String]) -> Element {
    let mut parent = document.body();
    for name in names {
        let ancestor = Element::create(document, name).unwrap();
        parent.append_child(&ancestor).unwrap();
        parent = ancestor;
    }
    parent
}

#[test]
fn the_text_and_sections_part_computes_as_chromium() {
    let oracle = oracle();
    let cases = oracle["cases"].as_object().unwrap();
    let mut differences = BTreeSet::new();
    let mut not_compared = BTreeSet::new();
    let mut compared = 0;
    // One document for every case: the part's rules have no sibling or
    // structural selectors, so cases cannot affect each other.
    let document = document();
    for (id, case) in cases {
        let computed: BTreeMap<String, String> =
            serde_json::from_value(case["computed"].clone()).unwrap();
        for name in computed.keys() {
            if !MODELLED.contains(&name.as_str()) {
                not_compared.insert(name.clone());
            }
        }
        let (target, reference) = if DOCUMENT_ELEMENTS.contains(&id.as_str()) {
            let own = self::document();
            let target = match id.as_str() {
                "html" => own.document_element(),
                _ => own.body(),
            };
            let reference = element(&own, &own.body(), "x-ref", &BTreeMap::new());
            (target, reference)
        } else {
            let tag = case["tag"].as_str().unwrap();
            let attributes: BTreeMap<String, String> =
                serde_json::from_value(case["attributes"].clone()).unwrap();
            let names: Vec<String> = match case.get("ancestors") {
                Some(names) => serde_json::from_value(names.clone()).unwrap(),
                None => Vec::new(),
            };
            let parent = ancestors(&document, &names);
            let target = element(&document, &parent, tag, &attributes);
            let reference = element(&document, &parent, "x-ref", &BTreeMap::new());
            (target, reference)
        };
        let style = target.computed_style().unwrap();
        let reference = reference.computed_style().unwrap();
        for name in MODELLED {
            let expected = match computed.get(*name) {
                Some(value) => value.clone(),
                None => div_value(&reference, name),
            };
            let actual = div_value(&style, name);
            compared += 1;
            if !same(&expected, &actual) {
                differences.insert((
                    id.clone(),
                    name.to_string(),
                    format!("Chromium {expected}, Div {actual}"),
                ));
            }
        }
    }
    let known: BTreeSet<(String, String)> = KNOWN_DIFFERENCES
        .iter()
        .map(|(id, name, _)| (id.to_string(), name.to_string()))
        .collect();
    let found: BTreeSet<(String, String)> = differences
        .iter()
        .map(|(id, name, _)| (id.clone(), name.clone()))
        .collect();
    let report: Vec<String> = differences
        .iter()
        .filter(|(id, name, _)| !known.contains(&(id.clone(), name.clone())))
        .map(|(id, name, detail)| format!("{id} {name}: {detail}"))
        .collect();
    assert!(report.is_empty(), "new differences:\n{}", report.join("\n"));
    let fixed: Vec<_> = known.difference(&found).collect();
    assert!(
        fixed.is_empty(),
        "listed differences that now match: {fixed:?}"
    );
    let expected_not_compared: BTreeSet<String> = NOT_COMPARED
        .iter()
        .map(|(name, _)| name.to_string())
        .collect();
    assert_eq!(
        not_compared, expected_not_compared,
        "longhands this test does not compare"
    );
    assert_eq!(compared, cases.len() * MODELLED.len());
}

/// The body's 8px margin (the oracle's `body` case): the document's own
/// `body` matches the sheet's `body` rule, and content cannot make another.
#[test]
fn the_body_has_its_8px_margin() {
    let oracle = oracle();
    let document = document();
    let body = document.body().computed_style().unwrap();
    for (name, margin) in [
        ("margin-top", body.margin_top),
        ("margin-right", body.margin_right),
        ("margin-bottom", body.margin_bottom),
        ("margin-left", body.margin_left),
    ] {
        assert_eq!(oracle["cases"]["body"]["computed"][name], "8px");
        assert_eq!(length(margin), "8px", "{name}");
    }
    assert!(Element::create(&document, "body").is_err());
}

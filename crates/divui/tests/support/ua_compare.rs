//! Compares a page Div builds with the values recorded from Chromium for the
//! same page: computed longhands, boxes and pixels.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use div::prelude::*;
use div::typed_style::{
    parse_literal, Color, FontFamily, FontStyleEnum, Length, LineHeight, RendererStyleValue,
    StyleColor, StyleProperty, StyleValue, TextDecorationLine, VerticalAlign,
};
use div::{ComputedStyle, PointerInput, PointerInputKind, StylePreset};
use serde_json::Value;

/// Values that differ, by case, element id and longhand (or `box`). `*`
/// matches any text and `|` separates alternatives.
pub struct Gap {
    pub case: &'static str,
    pub element: &'static str,
    pub property: &'static str,
    #[allow(dead_code)] // Read by people.
    pub reason: &'static str,
}

pub const fn gap(
    case: &'static str,
    element: &'static str,
    property: &'static str,
    reason: &'static str,
) -> Gap {
    Gap {
        case,
        element,
        property,
        reason,
    }
}

/// A recording, and how Div builds the pages it was made from.
pub struct Suite {
    /// The folder of `chromium-{linux,windows}.json`.
    pub fixtures: &'static str,
    pub preset: StylePreset,
    /// Registers the font of the cases that say `probe`.
    pub font: fn(&Document),
    pub gaps: &'static [Gap],
    /// Longhands that are recorded but not compared, each with the reason.
    pub not_compared: &'static [(&'static str, &'static str)],
}

fn fixture(folder: &str) -> Value {
    let platform = if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    let path = repository()
        .join(folder)
        .join(format!("chromium-{platform}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8);
    if color.a >= 1.0 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {})", (color.a * 100.0).round() / 100.0)
    }
}

fn style_color(style: &ComputedStyle, value: StyleColor) -> String {
    match value {
        StyleColor::Resolved(value) => color(value),
        StyleColor::CurrentColor => color(style.color),
    }
}

/// A length, or `None` for one whose used value Chromium reports instead.
fn length(value: Length) -> Option<String> {
    value
        .is_fixed()
        .then(|| format!("{}px", number(value.value())))
}

/// Div's computed value of `name`, spelt as `getComputedStyle` spells it.
/// `None` when the longhand is not compared.
fn div_value(style: &ComputedStyle, name: &str) -> Option<String> {
    let px = |width: i32| format!("{width}px");
    let line = |shown: bool, width: i32| px(if shown { width } else { 0 });
    Some(match name {
        "appearance" => kebab(style.appearance),
        "accent-color" => match &style.accent_color {
            None => "auto".into(),
            Some(accent) => color(accent.resolve(&style.color)),
        },
        "position" => kebab(style.position),
        "aspect-ratio" => match &style.aspect_ratio {
            None => "auto".into(),
            Some(ratio) => format!(
                "{}{} / {}",
                if ratio.auto_flag { "auto " } else { "" },
                number(ratio.ratio.0),
                number(ratio.ratio.1)
            ),
        },
        "background-color" => color(style.background_color),
        "border-top-color" => style_color(style, style.border_top_color),
        "border-right-color" => style_color(style, style.border_right_color),
        "border-bottom-color" => style_color(style, style.border_bottom_color),
        "border-left-color" => style_color(style, style.border_left_color),
        "border-top-style" => kebab(style.border_top_style),
        "border-right-style" => kebab(style.border_right_style),
        "border-bottom-style" => kebab(style.border_bottom_style),
        "border-left-style" => kebab(style.border_left_style),
        "border-top-width" => px(style.effective_border_top()),
        "border-right-width" => px(style.effective_border_right()),
        "border-bottom-width" => px(style.effective_border_bottom()),
        "border-left-width" => px(style.effective_border_left()),
        "border-collapse" => kebab(style.border_collapse),
        "-webkit-border-horizontal-spacing" => length(style.border_spacing.0)?,
        "-webkit-border-vertical-spacing" => length(style.border_spacing.1)?,
        "box-sizing" => kebab(style.box_sizing),
        "caption-side" => kebab(style.caption_side),
        "color" => color(style.color),
        "direction" => kebab(style.direction),
        "writing-mode" | "-webkit-writing-mode" => kebab(style.writing_mode),
        "text-orientation" | "-webkit-text-orientation" => kebab(style.text_orientation),
        "color-scheme" => match (style.color_scheme.light, style.color_scheme.dark) {
            (false, false) => "normal".to_owned(),
            (true, false) => "light".to_owned(),
            (false, true) => "dark".to_owned(),
            (true, true) => "light dark".to_owned(),
        },
        "display" => kebab(style.display),
        "float" => kebab(style.float),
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
            LineHeight::Number(value) => format!(
                "{}px",
                number(LineHeight::number_to_px(value, style.font_size))
            ),
            LineHeight::Length(value) => format!("{}px", number(value)),
            LineHeight::Percentage(value) => format!("{}%", number(value)),
        },
        "letter-spacing" if style.letter_spacing == 0.0 => "normal".to_owned(),
        "letter-spacing" => format!("{}px", number(style.letter_spacing)),
        "word-spacing" => format!("{}px", number(style.word_spacing)),
        "list-style-position" => kebab(style.list_style_position),
        "list-style-type" => style.list_style_type.to_css(),
        "margin-top" => length(style.margin_top)?,
        "margin-right" => length(style.margin_right)?,
        "margin-bottom" => length(style.margin_bottom)?,
        "margin-left" => length(style.margin_left)?,
        "opacity" => number(style.opacity),
        "outline-color" => style_color(style, style.outline_color),
        "outline-offset" => px(style.outline_offset),
        "outline-style" if style.outline_auto => "auto".to_owned(),
        "outline-style" => kebab(style.outline_style),
        "outline-width" => line(style.has_outline(), style.outline_width),
        "overflow-wrap" => kebab(style.overflow_wrap),
        "overflow-x" => kebab(style.overflow_x),
        "overflow-y" => kebab(style.overflow_y),
        "padding-top" => length(style.padding_top)?,
        "padding-right" => length(style.padding_right)?,
        "padding-bottom" => length(style.padding_bottom)?,
        "padding-left" => length(style.padding_left)?,
        "resize" => kebab(style.resize),
        "text-align" => kebab(style.text_align),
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
        "text-indent" => length(style.text_indent)?,
        "text-overflow" => kebab(style.text_overflow),
        "text-transform" => kebab(style.text_transform),
        "text-wrap-mode" => kebab(style.text_wrap_mode),
        "vertical-align" => match style.vertical_align {
            VerticalAlign::Length(value) => format!("{}px", number(value)),
            other => kebab(other),
        },
        "white-space-collapse" => kebab(style.white_space_collapse),
        _ => return None,
    })
}

/// The longhands compared on every element, whether Chromium's default
/// changes them or not.
const ALWAYS: &[&str] = &[
    "background-color",
    "border-top-style",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    "box-sizing",
    "color",
    "display",
    "font-size",
    "font-style",
    "font-weight",
    "letter-spacing",
    "list-style-position",
    "list-style-type",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "outline-style",
    "overflow-x",
    "overflow-y",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "text-align",
    "text-decoration-line",
    "text-indent",
    "text-transform",
    "text-wrap-mode",
    "vertical-align",
    "white-space-collapse",
];

/// Chromium serializes numbers to at most 6 significant digits; a Div value is
/// the same when it prints the same at Chromium's precision.
fn same(chromium: &str, div: &str) -> bool {
    if chromium == div {
        return true;
    }
    if chromium.starts_with("okl") {
        // Div keeps the sRGB colour, which `theme-tokens-v1` compares with
        // Chromium's own conversion.
        return match parse_literal(StyleProperty::Color, chromium) {
            Ok(StyleValue::Color(value))
            | Ok(StyleValue::Renderer(RendererStyleValue::Color(value))) => color(value) == div,
            _ => false,
        };
    }
    let (Some(a), Some(b)) = (chromium.strip_suffix("px"), div.strip_suffix("px")) else {
        return false;
    };
    let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) else {
        return false;
    };
    let decimals = chromium
        .trim_end_matches("px")
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    format!("{a:.decimals$}") == format!("{b:.decimals$}")
}

/// Hidden elements Div does not create yet; they draw nothing in Chromium.
const REJECTED: [&str; 3] = ["area", "noscript", "template"];

/// Append Chromium's parsed `node`, and collect the elements with an `id`.
fn build(document: &Document, parent: &Element, node: &Value, out: &mut Vec<(String, Element)>) {
    if let Some(text) = node.as_str() {
        parent.create_text_child(text).unwrap();
        return;
    }
    let tag = node[0].as_str().unwrap();
    if REJECTED.contains(&tag) {
        assert!(
            Element::create(document, tag).is_err(),
            "{tag} is no longer rejected"
        );
        return;
    }
    let element = Element::create(document, tag).unwrap();
    for (name, value) in node[1].as_object().unwrap() {
        let value = value.as_str().unwrap();
        element.set_attribute(name, value).unwrap();
        if name == "id" {
            out.push((value.to_owned(), element.clone()));
        }
    }
    parent.append_child(&element).unwrap();
    for child in node[2].as_array().unwrap() {
        build(document, &element, child, out);
    }
}

/// The drawn pixels of an item's row, as the capture's `ink` has them: their
/// bounding box relative to the item's box, and their summed darkness.
fn drawn(picture: &Bitmap, item: &[f64; 4]) -> ([f64; 4], f64) {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let (top, bottom) = (
        item[1].round() as usize,
        (item[1] + item[3]).round() as usize,
    );
    let mut bounds = [usize::MAX, usize::MAX, 0, 0];
    let mut darkness = 0.0;
    for y in top..bottom.min(height) {
        for x in 0..width {
            let pixel = &picture.pixels()[(y * width + x) * 4..][..4];
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u32::from);
            let luma = (r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16;
            if luma < 255 {
                darkness += f64::from(255 - luma);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y - top),
                    bounds[2].max(x + 1),
                    bounds[3].max(y - top + 1),
                ];
            }
        }
    }
    let [left, first, right, last] = bounds.map(|edge| edge as f64);
    ([left - item[0], first, right - item[0], last], darkness)
}

/// The pixels of an element that differ from the capture's, which has three
/// more pixels on each side: whether by more than one level, how many, and
/// the first few.
fn different_pixels(
    picture: &Bitmap,
    item: &[f64; 4],
    expected: &str,
) -> Option<(&'static str, String)> {
    let chromium = expected.split(' ').flat_map(|run| {
        let (color, count) = run.split_once('*').unwrap();
        let color = u32::from_str_radix(color, 16).unwrap().to_be_bytes();
        std::iter::repeat_n([color[1], color[2], color[3]], count.parse().unwrap())
    });
    let (left, top) = (item[0].round() as i64 - 3, item[1].round() as i64 - 3);
    let columns = (item[0] + item[2]).round() as i64 + 3 - left;
    let mut different = Vec::new();
    let mut property = "pixels-by-one-level";
    for (index, chromium) in chromium.enumerate() {
        let (x, y) = (index as i64 % columns, index as i64 / columns);
        let at = ((top + y) * i64::from(picture.width()) + left + x) as usize * 4;
        let div = &picture.pixels()[at..at + 3];
        if div != chromium {
            let hex = |c: &[u8]| c.iter().map(|c| format!("{c:02x}")).collect::<String>();
            let place = format!("({},{}) {}/{}", x - 3, y - 3, hex(&chromium), hex(div));
            // The worst pixels first.
            if (0..3).any(|channel| div[channel].abs_diff(chromium[channel]) > 1) {
                property = "pixels";
                different.insert(0, place);
            } else {
                different.push(place);
            }
        }
    }
    (!different.is_empty()).then(|| {
        // A run of one case shows more of them.
        let single = std::env::var_os("DIV_UA_CASE").is_some();
        let shown = different.len().min(if single { 80 } else { 6 });
        let different = format!("{}: {}", different.len(), different[..shown].join(" "));
        (property, different)
    })
}

fn matches(pattern: &str, name: &str) -> bool {
    pattern.split('|').any(|pattern| {
        let mut parts = pattern.split('*');
        let first = parts.next().unwrap();
        let Some(mut rest) = name.strip_prefix(first) else {
            return false;
        };
        let parts: Vec<&str> = parts.collect();
        if parts.is_empty() {
            return rest.is_empty();
        }
        for (index, part) in parts.iter().enumerate() {
            if index + 1 == parts.len() {
                return rest.ends_with(part);
            }
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
        true
    })
}

fn case_document(suite: &Suite, case: &Value) -> (Document, Vec<(String, Element)>) {
    let height = case["height"].as_f64().unwrap_or(600.0);
    let document = Document::new(800, height as i32).unwrap();
    document.set_style_preset(suite.preset).unwrap();
    if case["probe"].as_bool() == Some(true) {
        (suite.font)(&document);
    }
    if !case["dark"].is_null() {
        let root = document.document_element();
        root.set_attribute("style", "color-scheme: dark").unwrap();
    }
    let mut elements = Vec::new();
    for node in case["tree"].as_array().unwrap() {
        build(&document, &document.body(), node, &mut elements);
    }
    if let Some(id) = case["focus"].as_str() {
        let (_, element) = elements.iter().find(|(name, _)| name == id).unwrap();
        // A page script's focus shows as keyboard focus does.
        document.update_all().unwrap();
        element.focus().unwrap();
    }
    if let Some(state) = case["state"].as_array() {
        document.update_all().unwrap();
        let (_, element) = elements.iter().find(|(name, _)| *name == state[1]).unwrap();
        let bounds = element.bounding_rect().unwrap().unwrap();
        let (x, y) = (
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
        );
        let input = |kind| document.dispatch_pointer_input(PointerInput::mouse(kind, x, y));
        input(PointerInputKind::Move).unwrap();
        if state[0] == "press" {
            input(PointerInputKind::Down).unwrap();
        }
    }
    document.update_all().unwrap();
    (document, elements)
}

#[path = "mac_ua.rs"]
mod mac_ua;

/// Compare every value of every recorded case.
pub fn compare(suite: &Suite) {
    let mut mac = mac_ua::samples(suite.fixtures);
    let gaps = suite.gaps;
    let fixture = fixture(suite.fixtures);
    let reference: BTreeMap<String, String> =
        serde_json::from_value(fixture["reference"].clone()).unwrap();
    let only = std::env::var("DIV_UA_CASE").ok();
    let mut found = Vec::new();
    let mut used = BTreeSet::new();
    let mut not_compared = BTreeSet::new();
    let mut compared = 0usize;
    for (case_id, case) in fixture["cases"].as_object().unwrap() {
        if only.as_ref().is_some_and(|only| !matches(only, case_id)) {
            continue;
        }
        let (document, elements) = case_document(suite, case);
        // Under a dark `color-scheme` other values are every element's own.
        let mut reference = reference.clone();
        if let Some(dark) = case["dark"].as_object() {
            for (name, value) in dark {
                reference.insert(name.clone(), value.as_str().unwrap().to_owned());
            }
        }
        let mut picture = None;
        for (id, element) in &elements {
            let expected = &case["elements"][id];
            let style = element.computed_style().unwrap();
            let computed: BTreeMap<String, String> =
                serde_json::from_value(expected["computed"].clone()).unwrap();
            let names: BTreeSet<&str> = computed
                .keys()
                .map(String::as_str)
                .chain(ALWAYS.iter().copied())
                .collect();
            let mut differ = |property: &str, chromium: String, div: String| {
                let gap = gaps.iter().position(|gap: &Gap| {
                    matches(gap.case, case_id)
                        && matches(gap.element, id)
                        && matches(gap.property, property)
                });
                match gap {
                    Some(index) => {
                        used.insert(index);
                    }
                    None => {
                        let key = format!("{case_id}/{id} {property}");
                        match mac.remove(key.as_str()) {
                            Some(value) => assert_eq!(div, value, "{key}"),
                            None => found.push(format!("{key}: Chromium {chromium}, Div {div}")),
                        }
                    }
                }
            };
            for name in names {
                let Some(div) = div_value(&style, name) else {
                    if computed.contains_key(name)
                        && !name.starts_with("--")
                        && !suite.not_compared.iter().any(|(n, _)| *n == name)
                    {
                        not_compared.insert(name.to_owned());
                    }
                    continue;
                };
                compared += 1;
                // Chromium's `-webkit-center` centres text as `center` does.
                let chromium = computed.get(name).unwrap_or(&reference[name]);
                let chromium = match name {
                    "text-align" => chromium.trim_start_matches("-webkit-"),
                    _ => chromium,
                };
                if !same(chromium, &div) {
                    differ(name, chromium.to_owned(), div);
                }
            }
            let chromium: Vec<f64> = serde_json::from_value(expected["box"].clone()).unwrap();
            // Outside `probe` cases a box depends on the system's fonts, so
            // only the size of a control without text is compared.
            let rect = element.bounding_rect().unwrap();
            let div = rect.map_or([0.0; 4], |rect| {
                [rect.x, rect.y, rect.width, rect.height].map(f64::from)
            });
            let probe = case["probe"].as_bool() == Some(true);
            let control = element.attributes().unwrap().iter().any(|(name, value)| {
                name == "type" && ["checkbox", "radio", "range", "color"].contains(&value.as_str())
            }) || ["progress", "meter"]
                .contains(&element.local_name().unwrap().unwrap().as_str());
            let first = if probe {
                0
            } else if control {
                2
            } else {
                4
            };
            if let Some(ink) = expected["ink"].as_object() {
                let picture = picture.get_or_insert_with(|| document.render_to_bitmap().unwrap());
                let chromium: Vec<f64> = serde_json::from_value(ink["box"].clone()).unwrap();
                let (bounds, darkness) = drawn(picture, &div);
                compared += 1;
                // Shapes are the same pixels on every system. Text differs
                // with the system's rasterizer by at most a pixel a side, and
                // Div's disclosure triangles are up to a third of a pixel
                // taller or shorter than Chromium's.
                let shape = !case_id.contains("decimal")
                    && !case_id.contains("type")
                    && !["marker-ordinals", "marker-rtl"].contains(&case_id.as_str());
                let triangle = case_id.contains("disclosure");
                let slack = if shape && !triangle { 0.0 } else { 1.0 };
                let expected_darkness = ink["darkness"].as_f64().unwrap();
                if bounds
                    .iter()
                    .zip(&chromium)
                    .any(|(a, b)| (a - b).abs() > slack)
                    || (shape
                        && (darkness - expected_darkness).abs()
                            > expected_darkness * if triangle { 0.05 } else { 0.02 })
                {
                    differ(
                        "ink",
                        format!("{chromium:?} {expected_darkness}"),
                        format!("{bounds:?} {darkness}"),
                    );
                }
            }
            if let Some(expected) = expected["pixels"].as_str() {
                let picture = picture.get_or_insert_with(|| document.render_to_bitmap().unwrap());
                compared += 1;
                if let Some((property, different)) = different_pixels(picture, &div, expected) {
                    differ(property, String::new(), different);
                }
            }
            compared += 1;
            if (first..4).any(|index| (chromium[index] - div[index]).abs() > 0.005) {
                differ(
                    "box",
                    format!("{:?}", &chromium[first..]),
                    format!("{:?}", &div[first..]),
                );
            }
        }
    }
    if only.is_none() {
        assert!(mac.is_empty(), "M1 differences no longer present: {mac:?}");
        for (index, gap) in gaps.iter().enumerate() {
            if !used.contains(&index) {
                found.push(format!(
                    "the gap {}/{} {} is closed: remove it",
                    gap.case, gap.element, gap.property
                ));
            }
        }
        for name in not_compared {
            found.push(format!("{name} is neither compared nor listed"));
        }
    }
    assert!(
        found.is_empty(),
        "{} of {compared} values differ:\n{}",
        found.len(),
        found.join("\n")
    );
}

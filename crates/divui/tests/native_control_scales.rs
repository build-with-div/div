//! Every native control's default box at each display scale, against pinned
//! Chromium at real zoom (`native-control-boxes-v1`,
//! `tools/qualification/capture_native_control_boxes_oracle.py`). A control
//! keeps its size in CSS pixels on a scaled display, up to the rounding
//! Chromium does in device pixels.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

const FIXTURE: &str = if cfg!(target_os = "macos") {
    include_str!("../../../tests/fidelity/fixtures/native-control-boxes-v1/chromium-macos.json")
} else {
    include_str!("../../../tests/fidelity/fixtures/native-control-boxes-v1/chromium-linux.json")
};

const SCALES: &[f64] = &[1.0, 1.25, 1.5, 1.75, 2.0, 3.0];

/// Differences from Linux Chromium that come from the platform, at every
/// scale: Div writes a date and time as Chrome does on its own platform, and
/// on Windows that puts a space where Linux has ", " between date and time and
/// a narrow no-break space before AM or PM (`div_dom::date_field`). By how much
/// Div's width and height differ on Windows. The test fails when one of them is
/// gone, so the list cannot go stale.
const WINDOWS_TEXT: &[(&str, f32, f32)] = &[
    ("input_time", 8.0, 0.0),
    ("input_datetime-local", -8.0, 0.0),
];

/// Gap `windows-control-widths` (RFC 0011, item E), as in
/// `native_control_geometry.rs`: from 1.75 Chromium sizes a text field with
/// the unrounded average width of Linux fonts. The widths on Windows are not
/// recorded.
fn windows_text_width(name: &str, scale: f64) -> bool {
    let text = name == "textarea"
        || [
            "text", "search", "password", "email", "url", "tel", "number",
        ]
        .iter()
        .any(|kind| name == format!("input_{kind}"));
    cfg!(windows) && scale > 1.5 && text
}

/// Chromium on macOS rounds the width of a scrollbar down to whole device
/// pixels, and Div to the nearest, as Chromium on Linux and Windows. No window
/// on macOS has such a scale. Div's control is exactly one device pixel wider.
fn mac_scrollbar_rounded_down(name: &str, scale: f64) -> bool {
    cfg!(target_os = "macos")
        && (15.0 * scale).fract() >= 0.5
        && ["select_multiple", "select_size_3", "textarea"].contains(&name)
}

/// Gap `linux-ahem-advance`: on Linux, FreeType gives Ahem's glyphs an
/// advance of 16.00003 px at 16px (16.16 fixed point), so a width made of
/// shaped text, a label's or a date's parts, rounds up past Chromium's at
/// every scale, 1 too. Windows gives 16 and is compared exactly.
fn linux_label_width(name: &str) -> bool {
    let labelled = name.starts_with("select")
        || name == "button"
        || [
            "date",
            "time",
            "datetime-local",
            "month",
            "week",
            "file",
            "submit",
            "reset",
            "button_value",
        ]
        .iter()
        .any(|kind| name == format!("input_{kind}"));
    cfg!(target_os = "linux") && labelled
}

/// Gap `windows-arial-line`: a file field's button has Arial, whose normal line
/// on Windows is a device pixel shorter than Linux Chromium's at some scales.
/// There is no capture on Windows to say what is right there.
fn windows_file_height(name: &str) -> bool {
    cfg!(windows) && name == "input_file"
}

/// Div's size against Chromium's, with the known differences taken out.
fn compare(
    differences: &mut Vec<String>,
    fixture: &Value,
    scale: f64,
    name: &str,
    actual: (f32, f32),
) {
    let mut expected = recorded(fixture, scale, name);
    if mac_scrollbar_rounded_down(name, scale) {
        // In layout units of a 64th of a device pixel.
        let units = |width: f32| (f64::from(width) * scale * 64.0).round();
        if units(actual.0) == units(expected.0) + 64.0 {
            expected.0 = actual.0;
        }
    }
    let known = WINDOWS_TEXT
        .iter()
        .find(|(known, ..)| cfg!(windows) && *known == name);
    let (width, height) = known.map_or((Some(0.0), Some(0.0)), |(_, width, height)| {
        (Some(*width), Some(*height))
    });
    let height = height.filter(|_| !windows_file_height(name));
    let width = width.filter(|_| !windows_text_width(name, scale) && !linux_label_width(name));
    let same = |actual: f32, expected: f32, offset: Option<f32>| {
        offset.is_none_or(|offset| actual - offset == expected)
    };
    if !same(actual.0, expected.0, width) || !same(actual.1, expected.1, height) {
        differences.push(format!(
            "{name} at {scale}: {actual:?}, Chromium {expected:?}"
        ));
    }
    if scale == 1.0 && known.is_some() && !linux_label_width(name) && actual == expected {
        differences.push(format!("{name} is now right: take it off WINDOWS_TEXT"));
    }
}

fn recorded(document: &Value, scale: f64, name: &str) -> (f32, f32) {
    let value = &document["scales"][scale.to_string()]["native_controls"][name];
    let list: Vec<f32> = value
        .as_array()
        .unwrap_or_else(|| panic!("nothing recorded for {name} at {scale}"))
        .iter()
        .map(|item| item.as_f64().unwrap() as f32)
        .collect();
    (list[2], list[3])
}

fn size(element: &Element) -> (f32, f32) {
    let bounds = element.bounding_rect().unwrap().unwrap();
    (bounds.width, bounds.height)
}

/// The controls of the capture: name, tag, attributes and content (text, or
/// option labels).
fn controls() -> Vec<(
    String,
    &'static str,
    Vec<(&'static str, &'static str)>,
    Vec<&'static str>,
)> {
    let mut list = Vec::new();
    for kind in [
        "text",
        "search",
        "password",
        "email",
        "url",
        "tel",
        "number",
        "date",
        "time",
        "datetime-local",
        "month",
        "week",
        "color",
        "range",
        "checkbox",
        "radio",
        "file",
        "button",
        "submit",
        "reset",
    ] {
        list.push((
            format!("input_{kind}"),
            "input",
            vec![("type", kind)],
            vec![],
        ));
    }
    list.push((
        "input_button_value".into(),
        "input",
        vec![("type", "button"), ("value", "Go")],
        vec![],
    ));
    list.push(("button".into(), "button", vec![], vec!["Go"]));
    list.push(("select".into(), "select", vec![], vec!["One", "Two"]));
    list.push((
        "select_multiple".into(),
        "select",
        vec![("multiple", "")],
        vec!["One", "Two"],
    ));
    list.push((
        "select_size_3".into(),
        "select",
        vec![("size", "3")],
        vec!["One", "Two"],
    ));
    list.push(("textarea".into(), "textarea", vec![], vec![]));
    list.push(("progress".into(), "progress", vec![], vec![]));
    list.push(("meter".into(), "meter", vec![], vec![]));
    list
}

fn document(scale: f64) -> (Document, Element) {
    let document = Document::with_font_collection(
        ViewportMetrics::from_logical_size(640.0, 480.0, scale).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let host = Element::create(&document, "div").unwrap();
    host.set_attribute("style", "position:absolute;left:20px;top:20px")
        .unwrap();
    document.body().append_child(&host).unwrap();
    (document, host)
}

#[test]
fn native_controls_keep_their_css_size_at_every_display_scale() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut differences = Vec::new();
    for &scale in SCALES {
        let (document, host) = document(scale);
        for (name, tag, attributes, content) in controls() {
            let control = Element::create(&document, tag).unwrap();
            for (key, value) in &attributes {
                control.set_attribute(key, value).unwrap();
            }
            control.set_attribute("style", "font:16px Ahem").unwrap();
            if tag == "select" {
                for label in &content {
                    let option = Element::create(&document, "option").unwrap();
                    option.set_text(label).unwrap();
                    control.append_child(&option).unwrap();
                }
            } else if let Some(text) = content.first() {
                control.set_text(text).unwrap();
            }
            host.append_child(&control).unwrap();
            compare(&mut differences, &fixture, scale, &name, size(&control));
            control.remove().unwrap();
        }
        for kind in ["checkbox", "radio"] {
            for column in [false, true] {
                let flex = Element::create(&document, "div").unwrap();
                let direction = if column { ";flex-direction:column" } else { "" };
                flex.set_attribute(
                    "style",
                    &format!("display:flex;width:50px;height:50px{direction}"),
                )
                .unwrap();
                let control = Element::create(&document, "input").unwrap();
                control.set_attribute("type", kind).unwrap();
                let axis = if column { "height" } else { "width" };
                control
                    .set_attribute("style", &format!("{axis}:100%;margin:0"))
                    .unwrap();
                flex.append_child(&control).unwrap();
                host.append_child(&flex).unwrap();
                let name = format!("stretched_{kind}_{}", if column { "column" } else { "row" });
                compare(&mut differences, &fixture, scale, &name, size(&control));
                flex.remove().unwrap();
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
